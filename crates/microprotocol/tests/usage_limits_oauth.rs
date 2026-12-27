//! `UsageLimits::from_oauth_usage`: the usage endpoint's `five_hour` and `seven_day` objects as windows.

use microprotocol::ui_events::{UsageLimits, USAGE_SOURCE_CLAUDE_SUBSCRIPTION};
use serde_json::json;

#[test]
fn a_body_with_both_windows_gives_them_scaled_to_0_1_with_their_resets() {
    let body = json!({
        "five_hour": {"utilization": 24.0, "resets_at": "2000-01-01T00:00:00Z"},
        "seven_day": {"utilization": 3, "resets_at": "2000-01-01T11:00:00.123456+11:00"},
        "spend": {"enabled": true}
    });
    let limits = UsageLimits::from_oauth_usage(&body, 1794390000).unwrap();
    assert_eq!(limits.source, USAGE_SOURCE_CLAUDE_SUBSCRIPTION);
    assert_eq!(limits.observed_at, 1794390000);
    assert_eq!(limits.account, None);
    assert_eq!(limits.status, None);
    let seen: Vec<_> = limits.windows.iter().map(|w| (w.name.as_str(), w.fraction(), w.resets_at)).collect();
    assert_eq!(seen, [("five_hour", Some(0.24), Some(946684800)), ("seven_day", Some(0.03), Some(946684800))]);
}

#[test]
fn a_body_without_the_windows_gives_none() {
    for body in [
        json!({}),
        json!({"spend": {"enabled": true}}),
        json!({"five_hour": null, "seven_day": null}),
        json!({"five_hour": {}, "seven_day": "x"}),
        json!({"five_hour": {"utilization": "high", "resets_at": "soon"}}),
        json!([]),
    ] {
        assert_eq!(UsageLimits::from_oauth_usage(&body, 1), None, "{body}");
    }
}

#[test]
fn one_window_alone_and_a_figure_that_cannot_be_read_is_left_out_never_zero() {
    let body = json!({
        "five_hour": {"utilization": 7.2, "resets_at": "garbage"},
        "seven_day": {"utilization": -1, "resets_at": 946684800}
    });
    let limits = UsageLimits::from_oauth_usage(&body, 1).unwrap();
    assert_eq!(limits.windows[0].fraction(), Some(0.072));
    assert_eq!(limits.windows[0].resets_at, None);
    assert_eq!(limits.windows[1].utilization, None);
    assert_eq!(limits.windows[1].resets_at, Some(946684800));
}

#[test]
fn the_reset_times_read_as_rfc_3339_and_nothing_else() {
    let at = |text: &str| {
        UsageLimits::from_oauth_usage(&json!({"five_hour": {"resets_at": text}}), 1).and_then(|l| l.windows[0].resets_at)
    };
    assert_eq!(at("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(at("2038-01-19T03:14:07Z"), Some(2147483647));
    assert_eq!(at("2024-02-29T00:00:00-05:00"), Some(1709182800));
    for bad in ["2026-13-01T00:00:00Z", "2026-11-27", "2026-11-27T14:30:00", "2026-11-27T14:30:00+1100", ""] {
        assert_eq!(at(bad), None, "{bad}");
    }
}

#[test]
fn the_event_is_the_one_a_core_sends_and_decodes_as_it() {
    let body = json!({"five_hour": {"utilization": 12.0, "resets_at": 946684800}});
    let limits = UsageLimits::from_oauth_usage(&body, 5).unwrap();
    let wire = serde_json::to_value(&limits).unwrap();
    assert_eq!(wire["windows"][0]["utilization"], json!(0.12));
    assert!(wire.get("status").is_none() && wire.get("account").is_none());
    assert_eq!(serde_json::from_value::<UsageLimits>(wire).unwrap(), limits);
}
