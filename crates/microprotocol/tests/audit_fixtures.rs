//! docs/fixtures/audit-log/*.jsonl and docs/fixtures/audit-session.jsonl: the
//! log files verify as docs/audit-log.md says, `audit::append` writes the same
//! bytes the fixtures hold (so a writer in another language can be checked
//! against them), and the session stream round-trips through the frame types
//! and is what the log makes (docs/audit-log.md).

use std::fs;
use std::path::Path;

use microprotocol::audit::{Attach, Event, Filter, Input, Nano, NanoEvent, Query, Refused, KIND, KIND_NANO, LOCATION, NANO_ENTRIES_MAX, NANO_PER_MINUTE, TEXT_MAX};
use microprotocol_util::audit::{self, at_epoch, unseen_in, Break, BreakKind, Stamp, Verifier, Who};
use serde_json::{Map, Value};

const VALID: &str = include_str!("../../../docs/fixtures/audit-log/valid.jsonl");
const BROKEN: &str = include_str!("../../../docs/fixtures/audit-log/broken.jsonl");
const UNKNOWN: &str = include_str!("../../../docs/fixtures/audit-log/unknown-field.jsonl");
const NON_ASCII: &str = include_str!("../../../docs/fixtures/audit-log/non-ascii.jsonl");
const TORN: &str = include_str!("../../../docs/fixtures/audit-log/torn.jsonl");
const TRIMMED: &str = include_str!("../../../docs/fixtures/audit-log/trimmed.jsonl");
const NOTIFICATIONS: &str = include_str!("../../../docs/fixtures/audit-log/notifications.jsonl");
const NANO: &str = include_str!("../../../docs/fixtures/audit-log/nano.jsonl");
const ALERTS: &str = include_str!("../../../docs/fixtures/audit-log/alerts.jsonl");
const SCRIPT_NOTIFY: &str = include_str!("../../../docs/fixtures/audit-log/script-notify.jsonl");
const WEB_READS: &str = include_str!("../../../docs/fixtures/audit-log/web-reads.jsonl");
const WALL_CLOCK: &str = include_str!("../../../docs/fixtures/audit-log/wall-clock.jsonl");
const APPROVAL_CHOICE: &str = include_str!("../../../docs/fixtures/audit-log/approval-choice.jsonl");
const STREAM: &str = include_str!("../../../docs/fixtures/audit-session.jsonl");

fn entries(text: &str) -> Vec<Value> {
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn verify(text: &str) -> audit::Chain {
    let mut verifier = Verifier::new();
    for line in text.split('\n') {
        verifier.feed_line(line.as_bytes());
    }
    verifier.finish()
}

/// append each fixture entry's own fields through `audit::append_to`, as its writer would
fn replay(dir: &Path, log: &[Value]) {
    for entry in log {
        let object = entry.as_object().unwrap();
        let text = |key: &str| object.get(key).and_then(Value::as_str).map(str::to_string);
        let at = text("at").unwrap();
        let who = Who { agent: text("agent"), conversation: text("conversation"), microspace: text("microspace").unwrap(), host: text("host").unwrap() };
        let reserved = audit::RESERVED;
        let fields: Map<String, Value> = object.iter().filter(|(k, _)| !reserved.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
        let stamp = Stamp { epoch: at_epoch(&at).unwrap(), at };
        audit::append_to(dir, &stamp, &who, object["kind"].as_str().unwrap(), fields, false).unwrap();
    }
}

#[test]
fn the_valid_logs_verify_and_have_the_heads_the_doc_names() {
    for (name, text, head_seq) in [("valid", VALID, 8), ("unknown-field", UNKNOWN, 3), ("non-ascii", NON_ASCII, 2), ("notifications", NOTIFICATIONS, 13), ("nano", NANO, 15), ("alerts", ALERTS, 18), ("script-notify", SCRIPT_NOTIFY, 10), ("web-reads", WEB_READS, 7), ("wall-clock", WALL_CLOCK, 3), ("approval-choice", APPROVAL_CHOICE, 3)] {
        let chain = verify(text);
        assert!(chain.ok && chain.breaks.is_empty(), "{name}: {chain:?}");
        let head = chain.head.unwrap();
        assert_eq!(head.seq, head_seq, "{name}");
        assert_eq!(head.at, entries(text).last().unwrap()["at"].as_str().unwrap(), "{name}: head.at is the head entry's at");
        assert_eq!(chain.first_kept, audit::FirstKept::default(), "{name}");
    }
}

#[test]
fn append_writes_the_bytes_the_fixtures_hold() {
    for (name, text) in [("valid", VALID), ("unknown-field", UNKNOWN), ("non-ascii", NON_ASCII), ("notifications", NOTIFICATIONS), ("nano", NANO), ("alerts", ALERTS), ("script-notify", SCRIPT_NOTIFY), ("web-reads", WEB_READS), ("wall-clock", WALL_CLOCK), ("approval-choice", APPROVAL_CHOICE)] {
        let dir = tempfile::tempdir().unwrap();
        replay(dir.path(), &entries(text));
        let files = audit::segments(dir.path()).unwrap();
        assert_eq!(files.len(), 1, "{name}: every entry is on one UTC day");
        assert_eq!(fs::read_to_string(&files[0]).unwrap(), text, "{name}");
    }
}

#[test]
fn a_changed_entry_is_a_mismatch_at_its_seq() {
    let chain = verify(BROKEN);
    assert!(!chain.ok);
    assert_eq!(chain.breaks, [Break { seq: 4, kind: BreakKind::Mismatch }]);
    assert_eq!(chain.head.unwrap().seq, 8);
}

#[test]
fn a_torn_last_line_is_reported_and_not_a_failure() {
    let chain = verify(TORN);
    assert!(chain.ok, "{chain:?}");
    assert_eq!(chain.breaks, [Break { seq: 4, kind: BreakKind::Torn }]);
    assert_eq!(chain.head.unwrap().seq, 3);
    // and the writer finds the head before it, and the length and hash of what is torn
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("2026-11-22.jsonl");
    fs::write(&file, TORN).unwrap();
    let tail = audit::read_tail(&file).unwrap();
    assert_eq!(tail.head.unwrap().seq, 3);
    let fragment = TORN.rsplit('\n').next().unwrap();
    assert_eq!(fragment.len(), 40);
    let torn = tail.torn.unwrap();
    assert_eq!((torn.len, torn.sha256), (40, audit::sha256_hex(fragment.as_bytes())));
}

#[test]
fn a_log_after_a_trim_starts_at_its_first_kept() {
    let chain = verify(TRIMMED);
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    assert_eq!(chain.first_kept.seq, 4);
    assert_eq!(chain.first_kept.day, "2026-11-19");
    let log = entries(TRIMMED);
    assert_eq!(log[0]["seq"], 4);
    assert_eq!(log[0]["prev"], chain.first_kept.prev);
    assert_eq!(chain.head.unwrap().seq, 6);
}

/// what the audit session serves for a query: matching entries below `before`, newest first, a page of
/// them, and the `next` when older ones remain
fn serve(log: &[Value], query: &Query) -> (Vec<Value>, Option<u64>) {
    let mut matching: Vec<&Value> = log
        .iter()
        .rev()
        .filter(|e| query.before.is_none_or(|b| e["seq"].as_u64().unwrap() < b))
        .filter(|e| query.filter.matches(e))
        .collect();
    let size = query.page_size();
    let more = matching.len() > size;
    matching.truncate(size);
    let next = if more { matching.last().map(|e| e["seq"].as_u64().unwrap()) } else { None };
    (matching.into_iter().cloned().collect(), next)
}

#[test]
fn the_session_stream_round_trips_and_is_what_the_log_makes() {
    let log = entries(VALID);
    let (mut queries, mut pages, mut live, mut asked) = (0, 0, 0, 0);
    let mut pending: Option<Query> = None;
    let (mut last_up, mut refusals) = (None, 0);
    let mut asked_seqs: Vec<u64> = Vec::new();
    let mut follow = Filter::default();
    let (mut reports, mut marks, mut raised, mut refused_shape): (u32, u32, u64, Option<&str>) = (0, 0, 0, None);
    let (mut nano_frames, mut nano_written, mut cursor, mut offered): (u32, u32, u64, u64) = (0, 0, 0, 0);
    for (n, line) in STREAM.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "up" => {
                let input: Input = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&input).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                last_up = Some(match &input {
                    Input::Query(_) => Refused::Query,
                    Input::Follow(_) => Refused::Follow,
                    Input::Verify(_) => Refused::Verify,
                    Input::Notified(_) => Refused::Notified,
                    Input::Seen(_) => Refused::Seen,
                    Input::Nano(_) => Refused::Nano,
                });
                match input {
                    Input::Query(query) => {
                        queries += 1;
                        pending = Some(query);
                    }
                    Input::Follow(f) => follow = f.filter,
                    Input::Verify(v) => asked_seqs = v.seqs,
                    Input::Notified(report) => {
                        reports += 1;
                        // the harness refuses a shape error with the frame's own words
                        refused_shape = report.shape_error();
                        if refused_shape.is_none() {
                            assert!(report.title.chars().count() <= TEXT_MAX && report.body.chars().count() <= TEXT_MAX, "line {}", n + 1);
                        }
                    }
                    Input::Seen(seen) => {
                        marks += 1;
                        raised = seen.seq;
                    }
                    Input::Nano(nano) => {
                        nano_frames += 1;
                        refused_shape = nano.shape_error();
                        if refused_shape.is_none() {
                            assert!(nano.entries.len() <= NANO_ENTRIES_MAX, "line {}", n + 1);
                            // the cursor the harness answers with is the last client_seq of a frame it takes
                            offered = nano.entries.last().map_or(cursor, |e| e.client_seq);
                        }
                    }
                }
            }
            "down" => {
                let event: Event = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("line {}: {e}", n + 1));
                assert_eq!(&serde_json::to_value(&event).unwrap(), wire, "line {}: re-encoded differently", n + 1);
                match event {
                    Event::Snapshot(s) => {
                        assert!(s.chain.ok);
                        assert_eq!(s.chain.head.as_ref().unwrap().seq, 7);
                        assert_eq!(s.chain.unseen, unseen_in(&log[..7], s.chain.seen), "unseen is what is notable above the mark");
                    }
                    Event::Page(page) => {
                        pages += 1;
                        let (entries, next) = serve(&log, &pending.take().expect("a page answers a query"));
                        assert_eq!(page.entries, entries, "line {}", n + 1);
                        assert_eq!(page.next, next, "line {}", n + 1);
                    }
                    Event::Appended(appended) => {
                        live += 1;
                        assert!(appended.entries.iter().all(|e| follow.matches(e)), "line {}: passes the live filter", n + 1);
                        assert_eq!(appended.chain.head.as_ref().unwrap().seq, 8);
                        assert_eq!(appended.chain.unseen, unseen_in(&log, appended.chain.seen), "line {}", n + 1);
                    }
                    Event::Seen(marked) => {
                        assert_eq!(marked.chain.seen, raised, "the mark is the one raised, nothing lower being on it");
                        assert_eq!(marked.chain.unseen, unseen_in(&log, marked.chain.seen), "line {}", n + 1);
                        assert_eq!(marked.chain.unseen, 0, "everything notable is at or below seq 8");
                    }
                    Event::Nano(marked) => {
                        nano_written += 1;
                        cursor = offered;
                        assert_eq!(marked.chain.nano_seq, Some(cursor), "line {}: nano_seq is the new cursor", n + 1);
                        assert_eq!(marked.chain.unseen, unseen_in(&log, marked.chain.seen), "line {}", n + 1);
                    }
                    Event::Hashes(hashes) => {
                        asked += 1;
                        assert_eq!(hashes.hashes.iter().map(|h| h.seq).collect::<Vec<_>>(), asked_seqs, "in the order asked");
                        for h in &hashes.hashes {
                            let stored = log.iter().find(|e| e["seq"] == h.seq).map(|e| e["hash"].as_str().unwrap().to_string());
                            assert_eq!(h.hash, stored, "seq {}", h.seq);
                        }
                    }
                    Event::Error(failure) => {
                        refusals += 1;
                        assert_eq!(Some(failure.kind), last_up, "line {}: a refusal names the request before it", n + 1);
                        assert!(!failure.detail.is_empty(), "line {}", n + 1);
                        if matches!(failure.kind, Refused::Notified | Refused::Nano) && refused_shape.is_some() {
                            assert_eq!(Some(failure.detail.as_str()), refused_shape, "line {}: the detail is the shape error's text", n + 1);
                        }
                        refused_shape = None;
                        pending = None;
                    }
                    Event::Unknown => panic!("line {}: decoded as Unknown", n + 1),
                }
            }
            dir => panic!("line {}: dir is down or up: {dir}", n + 1),
        }
    }
    assert!(queries >= 2 && pages + refusals >= queries && live >= 1 && asked >= 1, "queries answered, a live append, a verify");
    assert!(refusals >= 2, "a refused query and a refused verify");
    assert!(reports >= 2 && marks >= 2, "a report that is taken and one that is refused, a mark that is raised and one that is refused");
    assert!(nano_frames >= 3 && nano_written >= 1 && cursor == 2, "a frame that is taken, one refused for its shape, one refused for the cap");
    assert!(STREAM.contains("\"next\":6") && STREAM.contains("\"hash\":null"));
}

#[test]
fn each_entry_v5_19_adds_is_in_the_notifications_log_and_reads_as_the_doc_says() {
    let log = entries(NOTIFICATIONS);
    let kinds_and_events: Vec<(&str, &str)> =
        log.iter().map(|e| (e["kind"].as_str().unwrap(), e.get("event").and_then(Value::as_str).unwrap_or(""))).collect();
    for want in [
        ("harness", "started"),
        ("harness", "resume-queue"),
        ("notification", "asked"),
        ("notification", "shown"),
        ("notification", "dismissed"),
        ("notification", "ended"),
        ("notification", "push-failed"),
        ("audit", "dropped"),
    ] {
        assert!(kinds_and_events.contains(&want), "{want:?}");
    }
    assert!(log.iter().any(|e| e["kind"] == "approval" && e["ask"] == "41" && e["call_id"] == "toolu_01e"), "an approval with its ask and call_id");
    assert!(log.iter().any(|e| e["kind"] == "mail" && e["first_from_other"] == true), "a mail that is the first from another");
    // the writers' own constants are the fixture's words
    assert!(log.iter().any(|e| e["kind"] == audit::KIND_NOTIFICATION) && log.iter().any(|e| e["kind"] == audit::KIND_HARNESS));
    assert!(log.iter().any(|e| e["event"] == audit::EVENT_DROPPED));
    // what is notable: the resume queue's report and the first mail from another, and no notification
    let notable: Vec<u64> = log.iter().filter(|e| audit::is_notable(e)).map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(notable, [2, 12]);
    assert_eq!(audit::unseen_in(&log, 0), 2);
    assert_eq!(audit::unseen_in(&log, 2), 1);
    assert_eq!(audit::unseen_in(&log, 12), 0);
    // the ask key joins an ask's entries: the approval, and everything of the notification but the shown mail
    let phone = Some(("2026-11-23-100000+0800".to_string(), "41".to_string()));
    let held = Some((audit::MOVER_SCOPE.to_string(), "held".to_string()));
    let keys: Vec<_> = log.iter().map(|e| (e["seq"].as_u64().unwrap(), audit::ask_key(e))).filter(|(_, key)| key.is_some()).collect();
    assert_eq!(
        keys.iter().map(|(seq, key)| (*seq, key.clone())).collect::<Vec<_>>(),
        [(3, phone.clone()), (4, phone.clone()), (5, phone.clone()), (6, phone.clone()), (7, phone.clone()), (8, phone), (9, held.clone()), (10, held.clone()), (11, held)]
    );
    // the text each kept is capped
    for entry in &log {
        for key in ["text", "title", "body"] {
            if let Some(text) = entry.get(key).and_then(Value::as_str) {
                assert!(text.chars().count() <= TEXT_MAX, "{key} of seq {}", entry["seq"]);
            }
        }
    }
}

#[test]
fn each_entry_v6_9_adds_is_in_the_alerts_log_and_reads_as_the_doc_says() {
    let log = entries(ALERTS);
    let kinds_and_events: Vec<(&str, &str)> =
        log.iter().map(|e| (e["kind"].as_str().unwrap(), e.get("event").and_then(Value::as_str).unwrap_or(""))).collect();
    for want in [
        ("config", "rules"),
        ("sandbox", "denied"),
        ("access", "paired"),
        ("access", "refused"),
        ("access", "forgotten"),
        ("notification", "alerted"),
        ("notification", "push-failed"),
        ("agent", "deleted"),
        ("agent", "archived"),
        ("audit", "break"),
    ] {
        assert!(kinds_and_events.contains(&want), "{want:?}");
    }
    // the writers' own constants are the fixture's words
    assert_eq!((audit::KIND_SANDBOX, audit::KIND_CONFIG, audit::KIND_ACCESS), ("sandbox", "config", "access"));
    assert_eq!((audit::EVENT_DENIED, audit::EVENT_REFUSED, audit::EVENT_ALERTED), ("denied", "refused", "alerted"));
    // each field the doc names for an entry is there
    let seq = |n: u64| log.iter().find(|e| e["seq"] == n).unwrap();
    assert!(seq(6)["sha"].as_str().is_some_and(|sha| sha.len() == 64), "a script-run carries the sha of the script");
    assert_eq!((seq(4)["grants"].as_str(), seq(4).get("pass_host")), (Some("five-minutes"), None));
    assert_eq!((seq(5)["grants"].as_str(), seq(5)["pass_host"].as_str()), (Some("read-pass"), Some("example.com")));
    assert_eq!((seq(8)["target_host"].as_str(), seq(8)["target_port"].as_u64()), (Some("example.com"), Some(443)));
    // `host` is the entry's own key for the machine: no event's own field is called that (append refuses it)
    assert!(log.iter().all(|e| e["host"] == "example-mac"));
    assert_eq!((seq(8)["op"].as_str(), seq(8)["call_id"].as_str(), seq(8)["count"].as_u64()), (Some("network"), Some("toolu_01c"), Some(2)), "a network denial joins its call");
    assert!(seq(8).get("fence").is_none() && seq(9).get("fence").is_none(), "fence is written only when true");
    assert_eq!(seq(10)["fence"], true);
    assert_eq!(seq(2)["files"].as_array().map(Vec::len), Some(2));
    assert_eq!(seq(13)["about"], 12, "an alerted entry names the entry it is about");
    assert_eq!((seq(15)["by"].as_str(), seq(15)["segments"].as_u64()), (Some("felix"), Some(3)));
    // the three rules, entry by entry
    let by = |rule: fn(&Value) -> bool| log.iter().filter(|e| rule(e)).map(|e| e["seq"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(by(audit::is_routine), [1, 3, 7], "the harness start and the two sandboxed tool calls");
    assert_eq!(by(audit::is_notable), [2, 6, 10, 11, 12, 14, 15, 16, 18]);
    assert_eq!(by(audit::is_alert), [10, 12, 18], "the fence denial, the refused token and the break");
    assert!(by(audit::is_alert).iter().all(|n| by(audit::is_notable).contains(n)), "every alert is notable");
    assert!(by(audit::is_routine).iter().all(|n| !by(audit::is_notable).contains(n)), "no routine entry is notable");
    assert_eq!(audit::unseen_in(&log, 0), 9);
    assert_eq!(audit::unseen_in(&log, 12), 4);
    // the Actions preset: everything but the routine ones
    let actions = Filter { hide_routine: true, ..Filter::default() };
    assert_eq!(log.iter().filter(|e| actions.matches(e)).count(), log.len() - 3);
    // an old push-failed entry, which v6.9.0 stops writing, still carries its ask key and moves nothing
    let old = seq(17);
    assert_eq!(audit::ask_key(old), None, "it has no conversation, as maha wrote it for an ask of the mover or a gone agent");
    assert!(!audit::is_notable(old) && !audit::is_alert(old) && !audit::is_routine(old));
    // an older reader's rules (6.8.0's notable) read every entry as a JSON value and need no type for the new kinds
    assert!(log.iter().all(|e| e.is_object()));
}

#[test]
fn each_entry_v6_14_adds_is_in_the_script_notify_log_and_reads_as_the_doc_says() {
    let log = entries(SCRIPT_NOTIFY);
    let seq = |n: u64| log.iter().find(|e| e["seq"] == n).unwrap();
    // the writers' own words are the fixture's
    assert_eq!((audit::WHAT_SCRIPT, audit::GIT_SCRIPTS), ("script", ["git-push", "git-branch-delete", "git-update-branch"]));
    let whys: Vec<&str> = log.iter().filter(|e| e["event"] == audit::EVENT_ALERTED).map(|e| e["why"].as_str().unwrap()).collect();
    assert_eq!(whys, [audit::WHY_CHANGED, audit::WHY_HELPERS_CHANGED, audit::WHY_NOTIFY, audit::WHY_NEW, "quarantined"], "each why, and a newer writer's");
    // a script-run's helpers_sha is a sha256 in hex, absent with no helpers; notify is written only when true
    for n in [1, 3, 10] {
        assert!(seq(n)["helpers_sha"].as_str().is_some_and(|sha| sha.len() == 64), "seq {n}");
    }
    assert!(seq(5).get("helpers_sha").is_none() && seq(7).get("helpers_sha").is_none(), "no helpers, no helpers_sha");
    assert_eq!(seq(5)["notify"], true);
    assert!(log.iter().filter(|e| e["kind"] == "script-run" && e["seq"] != 5).all(|e| e.get("notify").is_none()), "notify is written only when true");
    // an alerted names the run it is about, and its script
    for e in log.iter().filter(|e| e["event"] == audit::EVENT_ALERTED) {
        let about = seq(e["about"].as_u64().unwrap());
        assert_eq!((about["kind"].as_str(), about["script"].as_str()), (Some("script-run"), e["script"].as_str()), "seq {}", e["seq"]);
    }
    // the git scripts' runs are not notable; every other run and every script alert is; no alert is an alert
    let by = |rule: fn(&Value) -> bool| log.iter().filter(|e| rule(e)).map(|e| e["seq"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(by(audit::is_notable), [2, 4, 5, 6, 7, 8, 9, 10]);
    assert!(by(audit::is_alert).is_empty() && by(audit::is_routine).is_empty());
    assert_eq!(audit::unseen_in(&log, 0), 8);
    assert_eq!(audit::unseen_in(&log, 4), 6);
}

#[test]
fn each_entry_v7_6_adds_is_in_the_web_reads_log_and_reads_as_the_doc_says() {
    let log = entries(WEB_READS);
    assert_eq!((audit::EVENT_REPORTED, audit::DETAIL_READ_CAP, audit::DETAIL_READ_CAP_AGAIN, audit::DETAIL_SEND_CAP, audit::WHAT_WEB_READ), ("reported", "read-cap", "read-cap-again", "send-cap", "web-read"));
    let by = |rule: fn(&Value) -> bool| log.iter().filter(|e| rule(e)).map(|e| e["seq"].as_u64().unwrap()).collect::<Vec<_>>();
    // a reported read, a read-cap-again and a send-cap are notable; the first read-cap is also an alert;
    // the push is not notable (its reported entry is) and an ordinary denial is neither
    assert_eq!(by(audit::is_notable), [1, 2, 4, 5, 6]);
    assert_eq!(by(audit::is_alert), [4]);
    assert!(by(audit::is_routine).is_empty());
    // the notify flag is written only in notify mode, and the push names the reported entry it is about
    assert_eq!(log.iter().filter(|e| e.get("notify").is_some()).count(), 1);
    assert_eq!((log[2]["what"].as_str(), log[2]["about"].as_u64()), (Some("web-read"), Some(2)));
    assert_eq!(audit::unseen_in(&log, 0), 5);
}

#[test]
fn each_entry_v6_1_adds_is_in_the_nano_log_and_reads_as_the_doc_says() {
    let log = entries(NANO);
    assert_eq!(KIND_NANO, "nano");
    let nano: Vec<&Value> = log.iter().filter(|e| e["kind"] == KIND_NANO).collect();
    let events: Vec<&str> = nano.iter().map(|e| e["event"].as_str().unwrap()).collect();
    for want in ["prompt", "answer", "tool-call", "asked", "ended", "shown", "dropped"] {
        assert!(events.contains(&want), "{want}");
    }
    for entry in &nano {
        // what maha sets: who it came from, and no agent or conversation, which a phone has none of
        assert!(entry.get("agent").is_none() && entry.get("conversation").is_none());
        assert_eq!((entry["client"].as_str(), entry["remote"].as_bool()), (Some("phone"), Some(true)));
        assert!(microprotocol::audit::is_uuid(entry["client_id"].as_str().unwrap()));
        // privacy: sizes and counts only; no prompt or answer text under any name
        for key in ["text", "prompt", "body", "content"] {
            assert!(entry.get(key).is_none(), "{key} of seq {}", entry["seq"]);
        }
        for key in ["title", "why", "message"] {
            if let Some(text) = entry.get(key).and_then(Value::as_str) {
                assert!(text.chars().count() <= TEXT_MAX, "{key} of seq {}", entry["seq"]);
            }
        }
    }
    // what the phone sent is a frame's entries: the stored entry without the fields maha sets and
    // writes, and it reads back as one that has no shape error (and a `dropped` is not sendable)
    let sent: Vec<microprotocol::audit::NanoEntry> = nano
        .iter()
        .filter(|e| e["event"] != "dropped")
        .map(|e| {
            let mut wire = (*e).clone();
            let object = wire.as_object_mut().unwrap();
            for key in audit::RESERVED.iter().copied().chain(["client", "client_name", "remote", "client_id"]) {
                object.remove(key);
            }
            serde_json::from_value(wire).unwrap()
        })
        .collect();
    assert!(sent.iter().all(|e| e.shape_error().is_none() && e.capped() == *e));
    assert!(sent.windows(2).all(|pair| pair[0].client_seq < pair[1].client_seq));
    // one answer's entries share the pair (nano, answer); a retry gets a new number
    let key = |e: &&microprotocol::audit::NanoEntry| (e.nano.clone(), e.answer);
    assert_eq!(sent.iter().filter(|e| e.event == NanoEvent::Prompt).map(|e| key(&e)).collect::<std::collections::BTreeSet<_>>().len(), 3);
    assert!(sent.iter().any(|e| e.event == NanoEvent::Prompt && e.retry == Some(true) && e.answer == 2));
    // an unnamed conversation has no title, whatever the event
    let unnamed = sent[0].nano.clone();
    assert!(sent.iter().filter(|e| e.nano == unnamed).all(|e| e.title.is_none()));
    assert!(sent.iter().any(|e| e.title.as_deref() == Some("Trip planning")));
    // the gap is written by maha: it counts what the client_seq skipped, and the entry after it is the one it names
    let (at, dropped) = log.iter().enumerate().find(|(_, e)| e["event"] == "dropped").unwrap();
    let (before, after) = (log[at - 1]["client_seq"].as_u64().unwrap(), log[at + 1]["client_seq"].as_u64().unwrap());
    assert_eq!(dropped["count"].as_u64().unwrap(), after - before - 1);
    assert_eq!(dropped["oldest_client_at"], log[at + 1]["client_at"]);
    // a nano entry is never notable, and unseen counts the one mail after them and nothing else
    assert!(nano.iter().all(|e| !audit::is_notable(e)));
    let notable: Vec<u64> = log.iter().filter(|e| audit::is_notable(e)).map(|e| e["seq"].as_u64().unwrap()).collect();
    assert_eq!(notable, [15]);
    assert_eq!(audit::unseen_in(&log, 0), 1);
    // an entry has no ask key: the push question's `ask` belongs to the nano, not to the harness's asks
    assert!(log.iter().all(|e| audit::ask_key(e).is_none()));
    assert_eq!((NANO_PER_MINUTE, NANO_ENTRIES_MAX), (300, 50));
}

#[test]
fn a_reader_of_6_0_0_takes_the_nano_frames_and_entries_as_unknown() {
    // 6.0.0's Input and Event had no `audit-nano`; the same frames are what a newer harness's Event::Unknown and
    // an unknown kind in a page read as, so nothing in the stream breaks an older front end
    #[derive(serde::Deserialize, Debug, PartialEq)]
    #[serde(tag = "type")]
    enum Event600 {
        #[serde(rename = "audit")]
        Snapshot { chain: serde_json::Value },
        #[serde(other)]
        Unknown,
    }
    for (n, line) in STREAM.lines().enumerate() {
        let fixture: Value = serde_json::from_str(line).unwrap();
        let wire = &fixture["wire"];
        match (fixture["dir"].as_str().unwrap(), wire["type"].as_str().unwrap()) {
            ("down", "audit-nano") => assert_eq!(serde_json::from_value::<Event600>(wire.clone()).unwrap(), Event600::Unknown, "line {}", n + 1),
            ("down", "audit") => {
                // the chain it knows reads whole, and nano_seq is a key it does not look at
                let chain: audit::Chain = serde_json::from_value(wire["chain"].clone()).unwrap();
                assert!(chain.ok);
            }
            _ => {}
        }
    }
    // a log entry of the new kind is a row with an unknown kind to a reader that has no fixture for it: only
    // the entry's own keys are read, and the chain verifies without knowing the kind
    let chain = verify(NANO);
    assert!(chain.ok && chain.breaks.is_empty(), "{chain:?}");
    // a reader that has the Rust types of 6.1.0 reads a frame of a kind it does not know as unknown, too
    assert_eq!(serde_json::from_str::<Event>(r#"{"type":"audit-nano-ack","chain":{}}"#).unwrap(), Event::Unknown);
    // and an event a newer phone sends reads as unknown and fails the shape check, so the frame is refused
    let frame: Nano = serde_json::from_str(
        r#"{"client_id":"7b0e5a52-3c1d-4a8e-9f60-2d4c8e1b7a35","entries":[{"event":"retried","client_seq":1,"client_at":"2026-11-24 14:00:03+11:00","nano":"n","answer":1,"flavour":1}]}"#,
    )
    .unwrap();
    assert_eq!(frame.entries[0].event, NanoEvent::Unknown);
    assert_eq!(frame.shape_error(), Some("event is not one of prompt, answer, tool-call, asked, ended or shown"));
}

#[test]
fn the_kind_and_the_start_it_takes() {
    assert_eq!(KIND, "audit");
    assert_eq!(LOCATION, ".");
    let start = serde_json::json!({"type": "start", "kind": KIND, "location": LOCATION});
    assert!(start.get("payload").is_none(), "an attach with no client_id sends no payload, and its chain has no nano_seq");
    // v6.1.0: the payload, when there is one, is {"client_id"}
    let attach: Attach = serde_json::from_value(serde_json::json!({"client_id": "7b0e5a52-3c1d-4a8e-9f60-2d4c8e1b7a35", "more": 1})).unwrap();
    assert_eq!(attach.client_id.as_deref(), Some("7b0e5a52-3c1d-4a8e-9f60-2d4c8e1b7a35"));
    assert_eq!(serde_json::to_string(&Attach::default()).unwrap(), "{}");
}

#[test]
fn an_approval_names_its_choice_and_only_cancel_is_declined() {
    use microprotocol::limits::CANCEL_CHOICE;
    let log = entries(APPROVAL_CHOICE);
    let seen: Vec<(&str, &str)> = log.iter().map(|e| (e["choice"].as_str().unwrap(), e["answer"].as_str().unwrap())).collect();
    assert_eq!(seen, [("yes", "approved"), ("no", "approved"), ("cancel", "declined")]);
    for e in &log {
        assert_eq!(e["answer"] == "declined", e["choice"] == CANCEL_CHOICE);
        assert_eq!(e["subject"], "ask-yes-no", "the question never reaches the audit");
    }
}
