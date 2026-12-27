//! The extra-usage spend on the wire (docs/usage-limits.md, "The extra-usage spend"): the
//! `usage-spend` event, `Money`, and `UsageSpend::from_oauth_usage` over both shapes of the
//! endpoint's body. `docs/fixtures/usage-spend.jsonl` holds each body with the event it makes
//! (or null); `docs/protocol-catalog.jsonl` holds the event lines, which `protocol_fixtures.rs`
//! round-trips. The token the endpoint is called with is no part of any type or fixture.

use microprotocol::ui_events::{Event, Money, UsageSpend, MONEY_EXPONENT_MAX, SPEND_ERRORS, USAGE_SOURCE_CLAUDE_SUBSCRIPTION};
use serde::Deserialize;
use serde_json::{json, Value};

const FIXTURES: &str = include_str!("../../../docs/fixtures/usage-spend.jsonl");
const CATALOG: &str = include_str!("../../../docs/protocol-catalog.jsonl");

/// the events of a v6.8.0 reader: it has no `usage-spend`, and skips the line as it skips any unknown
#[derive(Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
enum Event680 {
    Notice {
        text: String,
    },
    #[serde(other)]
    Unknown,
}

fn usd(amount_minor: i64) -> Money {
    Money { amount_minor, currency: "USD".into(), exponent: 2 }
}

fn fixtures() -> Vec<Value> {
    FIXTURES.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

#[test]
fn every_body_makes_the_event_its_fixture_holds() {
    let all = fixtures();
    assert!(all.len() >= 10, "both shapes and the odd ones");
    for fixture in &all {
        let name = fixture["case"].as_str().unwrap();
        let made = UsageSpend::from_oauth_usage(&fixture["body"], fixture["fetched_at"].as_i64().unwrap());
        match &fixture["wire"] {
            Value::Null => assert_eq!(made, None, "{name}"),
            wire => {
                let spend = made.unwrap_or_else(|| panic!("{name}: no event"));
                assert_eq!(serde_json::to_value(Event::UsageSpend(spend.clone())).unwrap(), *wire, "{name}");
                // and the line decodes back to the same figures
                assert_eq!(serde_json::from_value::<Event>(wire.clone()).unwrap(), Event::UsageSpend(spend), "{name}");
            }
        }
    }
}

#[test]
fn the_fixtures_cover_what_the_design_says_a_missing_or_null_figure_looks_like() {
    let all = fixtures();
    let wire = |case: &str| all.iter().find(|f| f["case"].as_str().unwrap().starts_with(case)).unwrap()["wire"].clone();
    // a null balance is absent, never zero
    assert!(wire("current shape, capped, balance null").get("balance").is_none());
    // a null limit is `capped: false` with no `limit`
    let uncapped = wire("current shape, no cap");
    assert_eq!(uncapped["capped"], false);
    assert!(uncapped.get("limit").is_none() && uncapped["balance"]["amount_minor"] == 9932);
    // a legacy 0 or null limit is no cap too
    assert_eq!(wire("legacy shape, a limit of 0")["capped"], false);
    assert_eq!(wire("legacy shape, a null limit")["capped"], false);
    // a figure that can't be read is left out, and nothing becomes null or zero
    let bare = wire("current shape, every figure");
    assert_eq!(bare, json!({"type": "usage-spend", "source": "claude-subscription", "fetched_at": 1794390000}));
    assert!(CATALOG.lines().all(|l| !l.contains("\"usage-spend\"") || !l.contains("null")), "no null on the wire");
    // (a body that makes no event has a null `wire`: that is the answer, not a field of an event)
    assert!(all.iter().filter(|f| !f["wire"].is_null()).all(|f| !f["wire"].to_string().contains("null")));
}

#[test]
fn a_figure_is_only_read_in_its_own_unit_and_never_scaled_or_guessed() {
    let body = |spend: Value| json!({"spend": spend});
    let read = |spend: Value| UsageSpend::from_oauth_usage(&body(spend), 1).unwrap();
    // a money needs all three fields
    assert_eq!(read(json!({"used": {"amount_minor": 5, "exponent": 2}})).used, None);
    assert_eq!(read(json!({"used": {"currency": "USD", "exponent": 2}})).used, None);
    assert_eq!(read(json!({"used": {"amount_minor": 5, "currency": "USD"}})).used, None);
    // an exponent past the cap, a float, a string and a negative exponent are dropped
    let exponent = MONEY_EXPONENT_MAX;
    assert_eq!(read(json!({"used": {"amount_minor": 5, "currency": "USD", "exponent": exponent}})).used.map(|m| m.exponent), Some(exponent));
    assert_eq!(read(json!({"used": {"amount_minor": 5, "currency": "USD", "exponent": exponent + 1}})).used, None);
    assert_eq!(read(json!({"used": {"amount_minor": 5, "currency": "USD", "exponent": -2}})).used, None);
    assert_eq!(read(json!({"used": {"amount_minor": "5", "currency": "USD", "exponent": 2}})).used, None);
    assert_eq!(read(json!({"used": {"amount_minor": 5.0, "currency": "USD", "exponent": 2}})).used, None, "never a float on the current shape");
    // an amount past an i64 is dropped, not wrapped
    assert_eq!(read(json!({"used": {"amount_minor": 18446744073709551615u64, "currency": "USD", "exponent": 2}})).used, None);
    // a limit in another unit than the spend gives no `limit_hit`
    let mixed = read(json!({"used": {"amount_minor": 5000, "currency": "USD", "exponent": 2}, "limit": {"amount_minor": 100, "currency": "USD", "exponent": 0}}));
    assert_eq!((mixed.capped, mixed.limit_hit), (Some(true), None));
    // a spend of exactly the cap, and over it, has reached it
    let at = read(json!({"used": {"amount_minor": 100, "currency": "USD", "exponent": 2}, "limit": {"amount_minor": 100, "currency": "USD", "exponent": 2}}));
    let over = read(json!({"used": {"amount_minor": 150, "currency": "USD", "exponent": 2}, "limit": {"amount_minor": 100, "currency": "USD", "exponent": 2}}));
    assert_eq!((at.limit_hit, over.limit_hit), (Some(true), Some(true)));
    // a cap that is not an object or null is not known
    let odd = read(json!({"limit": "none"}));
    assert_eq!((odd.capped, odd.limit), (None, None));
    // an empty `spend` object is still a figure set, with nothing in it
    assert_eq!(read(json!({})), UsageSpend::empty(USAGE_SOURCE_CLAUDE_SUBSCRIPTION, 1));
}

#[test]
fn money_is_shown_for_a_person_and_subtracted_only_in_one_unit() {
    assert_eq!(usd(541).display(), "US$5.41");
    assert_eq!(usd(2000).display(), "US$20.00");
    assert_eq!(usd(5).display(), "US$0.05");
    assert_eq!(usd(0).display(), "US$0.00");
    assert_eq!(usd(-5).display(), "-US$0.05");
    assert_eq!(usd(-1459).display(), "-US$14.59");
    assert_eq!(usd(i64::MIN).display(), "-US$92233720368547758.08", "no overflow at the end of the range");
    assert_eq!(Money { amount_minor: 500, currency: "JPY".into(), exponent: 0 }.display(), "JPY 500");
    assert_eq!(Money { amount_minor: 1234, currency: "EUR".into(), exponent: 3 }.display(), "\u{20ac}1.234");
    assert_eq!(Money { amount_minor: 3000, currency: "AUD".into(), exponent: 2 }.display(), "A$30.00");
    assert_eq!(Money { amount_minor: 3000, currency: "XYZ".into(), exponent: 2 }.display(), "XYZ 30.00");
    assert_eq!(Money { amount_minor: 541, currency: "USD".into(), exponent: 40 }.display(), "541e-40 USD", "an absurd exponent is shown raw, not wrong");
    // the headroom: the cap less the spend, never converted
    assert_eq!(usd(2000).minus(&usd(541)), Some(usd(1459)));
    assert_eq!(usd(541).minus(&usd(2000)), Some(usd(-1459)), "may be negative");
    assert_eq!(usd(2000).minus(&usd(2000)).map(|m| m.display()), Some("US$0.00".to_string()));
    assert_eq!(usd(1).minus(&Money { amount_minor: 1, currency: "AUD".into(), exponent: 2 }), None, "another currency");
    assert_eq!(usd(1).minus(&Money { amount_minor: 1, currency: "USD".into(), exponent: 0 }), None, "another exponent");
    assert_eq!(usd(i64::MIN).minus(&usd(1)), None, "an overflow answers nothing");
    assert!(usd(1).same_unit(&usd(2)));
}

#[test]
fn the_event_leaves_out_what_it_lacks_and_requires_only_the_source_and_the_time() {
    let spend = UsageSpend::empty(USAGE_SOURCE_CLAUDE_SUBSCRIPTION, 1794390000);
    let wire = serde_json::to_value(Event::UsageSpend(spend.clone())).unwrap();
    assert_eq!(wire, json!({"type": "usage-spend", "source": "claude-subscription", "fetched_at": 1794390000}));
    assert_eq!(serde_json::from_value::<Event>(wire).unwrap(), Event::UsageSpend(spend));
    for missing in ["source", "fetched_at"] {
        let mut line = json!({"type": "usage-spend", "source": "claude-subscription", "fetched_at": 1});
        line.as_object_mut().unwrap().remove(missing);
        assert!(serde_json::from_value::<Event>(line).is_err(), "{missing} is required");
    }
    // a money with a field left out does not decode: it is never sent that way
    let bad = json!({"type": "usage-spend", "source": "s", "fetched_at": 1, "used": {"amount_minor": 5, "currency": "USD"}});
    assert!(serde_json::from_value::<Event>(bad).is_err());
    // a newer sender's extra key is ignored
    let newer = json!({"type": "usage-spend", "source": "s", "fetched_at": 1, "next_after": 99, "backoff": 300});
    assert_eq!(serde_json::from_value::<Event>(newer).unwrap(), Event::UsageSpend(UsageSpend::empty("s", 1)));
}

#[test]
fn the_cache_file_is_the_event_with_two_more_keys_and_decodes_as_it() {
    // $(user-state)/usage-spend.json: the figures as the wire has them, plus when to fetch next
    let file = json!({
        "source": "claude-subscription", "fetched_at": 1794390000, "enabled": true,
        "used": {"amount_minor": 541, "currency": "USD", "exponent": 2},
        "next_after": 1794390300, "backoff": 300,
    });
    let spend: UsageSpend = serde_json::from_value(file).unwrap();
    assert_eq!((spend.used, spend.enabled, spend.fetched_at), (Some(usd(541)), Some(true), 1794390000));
}

#[test]
fn newer_figures_supersede_older_ones_and_a_failure_keeps_the_figures() {
    let at = |fetched_at| UsageSpend::empty(USAGE_SOURCE_CLAUDE_SUBSCRIPTION, fetched_at);
    assert!(at(10).supersedes(&at(9)));
    assert!(at(10).supersedes(&at(10)), "a tie goes to the later arrival");
    assert!(!at(9).supersedes(&at(10)));
    let mut figures = at(100);
    figures.used = Some(usd(541));
    let failed = figures.clone().failed(400, "rate-limited");
    assert_eq!((failed.fetched_at, failed.failed_at, failed.error.as_deref(), failed.used.clone()), (100, Some(400), Some("rate-limited"), Some(usd(541))));
    assert!(SPEND_ERRORS.contains(&"rate-limited") && SPEND_ERRORS.contains(&"unauthorised"));
    // a failure's fields are optional on the wire
    assert!(serde_json::to_value(&figures).unwrap().get("failed_at").is_none());
    assert_eq!(serde_json::to_value(&failed).unwrap()["error"], "rate-limited");
}

#[test]
fn a_reader_of_6_8_0_skips_the_new_event() {
    for line in CATALOG.lines().filter(|l| l.contains("\"usage-spend\"")) {
        let fixture: Value = serde_json::from_str(line).unwrap();
        assert_eq!(serde_json::from_value::<Event680>(fixture["wire"].clone()).unwrap(), Event680::Unknown, "{line}");
    }
    assert_eq!(CATALOG.lines().filter(|l| l.contains("\"usage-spend\"")).count(), 4, "capped, uncapped with a balance, a failed fetch, and one for an account");
    assert_eq!(serde_json::from_str::<Event680>(r#"{"type":"notice","text":"x"}"#).unwrap(), Event680::Notice { text: "x".into() });
}

#[test]
fn no_token_or_header_is_in_any_fixture() {
    // the fixtures hold figures only: no header, token or bearer, in any case
    // (the catalog's `mcp-token` and `mcp-token-wanted` lines name an `authorization` field, with a made-up value)
    let catalog: String = CATALOG.lines().filter(|l| !l.contains("\"type\": \"mcp-token")).collect::<Vec<_>>().join("\n");
    for text in [FIXTURES, catalog.as_str()] {
        let lower = text.to_lowercase();
        for word in ["bearer", "accesstoken", "access_token", "authorization", "sk-ant", "anthropic-beta", "oauth-2025", "x-api-key"] {
            assert!(!lower.contains(word), "{word}");
        }
    }
}
