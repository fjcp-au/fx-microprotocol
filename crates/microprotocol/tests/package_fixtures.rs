//! docs/fixtures/agent-packages.jsonl: the files and frames of agents as
//! packages (docs/agent-packages.md) --- `agent.json`, `conversation/meta.json`,
//! `mica.lock`, the `rescan` request and its answer, the summary's added fields
//! and the listing's `stamp` and `slug`.
//!
//! Each `wire` decodes into its type and re-encodes to the same object (a
//! listing entry keeps only the two keys the typed view has, and a meta that
//! a newer build wrote with a value this build cannot read loses that value,
//! both checked below); the older-reader tests read the same lines as a build
//! that predates the packages.

use microprotocol::agents::{Role, SummaryFields};
use microprotocol::file_session::View;
use microprotocol::packages::{AgentJson, AttachAgent, AttachReason, AttachRefused, AgentAttached, ConversationMeta, DetachAgent, AgentDetached, ListingFields, LockRecord,
                              NewAgentFromCopy, NewAgentMade, Rescan, Rescanned};
use serde::Deserialize;
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/agent-packages.jsonl");

fn lines(link: &str) -> Vec<Value> {
    let all: Vec<Value> = STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect();
    all.into_iter().filter(|l| l["link"] == link).collect()
}

fn round_trips<T: serde::Serialize + for<'a> Deserialize<'a>>(link: &str) -> Vec<T> {
    let found = lines(link);
    assert!(!found.is_empty(), "no `{link}` lines");
    found
        .iter()
        .map(|l| {
            let value: T = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
            assert_eq!(serde_json::to_value(&value).unwrap(), l["wire"], "re-encoded differently: {l}");
            value
        })
        .collect()
}

/// what a build before the packages read of a summary
#[derive(Debug, Deserialize)]
struct SummaryFields6100 {
    #[serde(default)]
    starter: Option<String>,
    #[serde(default)]
    home: Option<String>,
}

#[test]
fn agent_json_lines_round_trip() {
    let agents: Vec<AgentJson> = round_trips("agent-json");
    assert_eq!((agents[0].role.clone(), agents[0].about.as_deref()), (Some(Role::new("coding")), None));
    assert_eq!((agents[1].is_file_agent(), agents[1].name.as_deref()), (true, None));
    assert!(agents.iter().all(AgentJson::readable));
    // a key a newer build added is kept, and written back
    assert_eq!(agents[2].extra.get("future"), Some(&serde_json::json!({"a": 1})));
}

#[test]
fn meta_lines_read_through_the_typed_view_and_keep_the_stamp_and_the_new_keys() {
    let metas = lines("meta");
    let file: ConversationMeta = serde_json::from_value(metas[0]["wire"].clone()).unwrap();
    assert_eq!(serde_json::to_value(&file).unwrap(), metas[0]["wire"]);
    assert_eq!((file.stamp.as_deref(), file.kind, file.file_id.as_ref().map(|f| f.inode)), (Some("2026-11-27-110500+0800"), Some(View::Editor), Some(9137)));
    assert_eq!(file.moved_from("/Users/me/Development/fx-agents/_common/fx-microprotocol"), None);
    assert_eq!(file.moved_from("/home/x/fx-microprotocol").map(|r| r.starts_with("/Users/")), Some(true));
    // a file from before the packages: no stamp (the folder's name has it), and its `home` is kept, whole
    let old: ConversationMeta = serde_json::from_value(metas[1]["wire"].clone()).unwrap();
    assert_eq!((old.stamp.as_deref(), old.kind, old.cwd.as_deref()), (None, None, Some("docs")));
    assert_eq!(serde_json::to_value(&old).unwrap(), metas[1]["wire"]);
    // a kind and a flag this build cannot read cost only themselves: the stamp is read, and the rest
    let odd: ConversationMeta = serde_json::from_value(metas[2]["wire"].clone()).unwrap();
    assert_eq!((odd.stamp.as_deref(), odd.kind, odd.starred), (Some("2026-11-27-130000+0800"), None, false));
    let mut expected = metas[2]["wire"].clone();
    expected.as_object_mut().unwrap().retain(|key, _| key != "kind" && key != "starred");
    assert_eq!(serde_json::to_value(&odd).unwrap(), expected);
}

#[test]
fn lock_lines_round_trip_and_a_record_without_host_counts_as_this_host() {
    let locks: Vec<LockRecord> = lines("lock").iter().map(|l| serde_json::from_value(l["wire"].clone()).unwrap()).collect();
    assert_eq!((locks[0].host.as_deref(), locks[1].host.as_deref()), (Some("example-mac"), None));
    assert!(locks[0].held("example-mac", |_| true) && locks[0].stale("other-mac", |_| true));
    assert!(locks[1].held("other-mac", |_| true));
    // the record re-encodes whole, format and version as the file has them
    for (lock, line) in locks.iter().zip(lines("lock")) {
        assert_eq!(serde_json::to_value(lock).unwrap(), line["wire"]);
    }
}

#[test]
fn the_rescan_request_and_its_answer_round_trip_and_echo_the_req() {
    let up: Vec<Rescan> = lines("rescan").iter().filter(|l| l["dir"] == "up").map(|l| serde_json::from_value(l["wire"].clone()).unwrap()).collect();
    let down: Vec<Rescanned> = lines("rescan").iter().filter(|l| l["dir"] == "down").map(|l| serde_json::from_value(l["wire"].clone()).unwrap()).collect();
    assert_eq!((up.len(), down.len()), (1, 1));
    assert_eq!((&up[0].location, &up[0].req), (&down[0].location, &down[0].req));
    for (line, expected) in lines("rescan").iter().zip([serde_json::to_value(&up[0]).unwrap(), serde_json::to_value(&down[0]).unwrap()]) {
        assert_eq!(line["wire"], expected);
    }
}

#[test]
fn the_new_agent_from_copy_request_and_its_answer_round_trip_and_echo_the_req() {
    let found = lines("new-agent-from-copy");
    assert_eq!(found.len(), 2);
    let up: NewAgentFromCopy = serde_json::from_value(found[0]["wire"].clone()).unwrap();
    let down: NewAgentMade = serde_json::from_value(found[1]["wire"].clone()).unwrap();
    assert_eq!((&up.location, &up.req, &up.path), (&down.location, &down.req, &down.path));
    assert_eq!(down.conversation, "2026-12-02-170000+0800");
    assert_eq!(serde_json::to_value(&up).unwrap(), found[0]["wire"]);
    assert_eq!(serde_json::to_value(&down).unwrap(), found[1]["wire"]);
}

#[test]
fn the_attach_and_detach_requests_and_their_answers_round_trip_and_echo_the_req() {
    let found = lines("attach");
    assert_eq!(found.len(), 4);
    let attach: AttachAgent = serde_json::from_value(found[0]["wire"].clone()).unwrap();
    let attached: AgentAttached = serde_json::from_value(found[1]["wire"].clone()).unwrap();
    assert_eq!((&attach.location, &attach.req, &attach.agent, &attach.path), (&attached.location, &attached.req, &attached.agent, &attached.path));
    assert_eq!(attached.package, "docs/notes.md.agent");
    let detach: DetachAgent = serde_json::from_value(found[2]["wire"].clone()).unwrap();
    let detached: AgentDetached = serde_json::from_value(found[3]["wire"].clone()).unwrap();
    assert_eq!((&detach.location, &detach.req, &detach.agent), (&detached.location, &detached.req, &detached.agent));
    assert_eq!(detached.package, "docs/untitled.agent");
    let re_encoded = [serde_json::to_value(&attach).unwrap(), serde_json::to_value(&attached).unwrap(), serde_json::to_value(&detach).unwrap(), serde_json::to_value(&detached).unwrap()];
    for (line, expected) in found.iter().zip(re_encoded) {
        assert_eq!(line["wire"], expected);
    }
}

#[test]
fn every_refusal_reads_with_its_code_and_re_encodes_the_same() {
    let refusals: Vec<AttachRefused> = round_trips("attach-refused");
    let reasons: Vec<Option<AttachReason>> = refusals.iter().map(|r| r.reason).collect();
    assert_eq!(reasons, [Some(AttachReason::FileHasAgent), Some(AttachReason::AgentBusy), Some(AttachReason::OutsideMicrospace), Some(AttachReason::NotAFile),
                         Some(AttachReason::HeldElsewhere), Some(AttachReason::NotFound), Some(AttachReason::NotAttached), None]);
    assert_eq!(refusals[0].file_agent.as_deref(), Some("2026-11-12-101500+1100"));
    assert!(refusals[1..].iter().all(|r| r.file_agent.is_none()), "only file-has-agent names an agent");
    let newer: AttachRefused = serde_json::from_value(serde_json::json!({"type": "error", "message": "m", "reason": "disk-full"})).unwrap();
    assert_eq!(newer.reason, Some(AttachReason::Other), "a newer code falls back to the message");
}

#[test]
fn summary_lines_carry_the_package_fields_and_an_older_reader_ignores_them() {
    let summaries: Vec<SummaryFields> = round_trips("summary");
    assert_eq!(summaries[0].package.as_deref(), Some("docs/notes.md.agent"));
    assert_eq!((summaries[0].lost, summaries[0].copy, summaries[0].clash), (true, false, false));
    assert!(summaries[1].copy && !summaries[1].lost);
    assert!(summaries[2].clash);
    assert_eq!(summaries[3].placed.as_deref(), Some("moved from tools/inner/notes.md: it is in a nested microspace"));
    assert!(summaries[..3].iter().all(|s| s.placed.is_none()), "left out when not placed");
    assert_eq!(summaries[4].about.as_deref(), Some("notes.md"));
    assert!(summaries[..4].iter().all(|s| s.about.is_none()), "left out when no file is attached");
    // before the packages: none of these keys, and an older reader of the new lines is not troubled
    let before: SummaryFields = serde_json::from_value(serde_json::json!({"starter": "felix", "home": "."})).unwrap();
    assert_eq!((before.package, before.lost, before.copy, before.clash, before.placed), (None, false, false, false, None));
    assert_eq!(serde_json::to_value(SummaryFields::default()).unwrap(), serde_json::json!({}), "no placed key when absent");
    for line in lines("summary") {
        let old: SummaryFields6100 = serde_json::from_value(line["wire"].clone()).unwrap();
        assert_eq!((old.starter.as_deref(), old.home), (Some("felix"), None));
    }
}

#[test]
fn listing_entries_keep_their_other_keys_and_only_the_clash_loser_has_no_slug() {
    let entries = lines("listing");
    let listing: Vec<ListingFields> = entries.iter().map(|l| serde_json::from_value(l["wire"].clone()).unwrap()).collect();
    // the typed view re-encodes its two keys as the entry has them (a null slug is an absent one)
    for (fields, entry) in listing.iter().zip(&entries) {
        for (key, value) in serde_json::to_value(fields).unwrap().as_object().unwrap() {
            assert_eq!(&entry["wire"][key], value, "{key}");
        }
    }
    assert_eq!(listing.iter().map(|l| l.slug.as_deref()).collect::<Vec<_>>(), [Some("engineer"), Some("docs/README.md"), None]);
    assert_eq!(listing.iter().map(|l| l.placed.as_deref()).collect::<Vec<_>>(), [Some("moved from tmp/engineer: no agent may live in tmp"), None, None]);
    // `id` is the entry's own, as it was: the package's path, never the stamp, and no two entries share one
    let mut ids: Vec<&str> = entries.iter().map(|e| e["wire"]["id"].as_str().unwrap()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), entries.len(), "ids must be unique");
    for entry in &entries {
        assert_ne!(entry["wire"]["id"], entry["wire"]["stamp"]);
        assert!(entry["wire"].get("short").is_some() && entry["wire"].get("holder").is_some());
    }
    assert!(listing[1].answers_to("docs/README.md") && listing[1].answers_to("2026-11-27-110500+0800"));
    assert!(!listing[2].answers_to("engineer") && listing[2].answers_to("2026-11-26-090000+0800"));
}

#[test]
fn package_owner_matches_the_fixtures() {
    let found = lines("package-owner");
    assert!(!found.is_empty(), "no `package-owner` lines");
    for line in found {
        let package = line["wire"]["package"].as_str().unwrap();
        let owner = line["wire"]["owner"].as_str().unwrap();
        let got = microprotocol_util::locations::package_owner(std::path::Path::new(package));
        // a bare package's parent is the empty path, which the fixtures write as "."
        let got = if got.as_os_str().is_empty() { std::path::Path::new(".") } else { got };
        assert_eq!(got, std::path::Path::new(owner), "{package}");
    }
}
