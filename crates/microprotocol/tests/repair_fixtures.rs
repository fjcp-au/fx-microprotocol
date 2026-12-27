//! docs/fixtures/file-session-repair.jsonl: a `repair` of an orphaned file
//! conversation, its reply, the refusals, the orphan's candidates and a folder
//! conversation's `cwd_id` (docs/file-sessions.md, "Re-pairing").
//!
//! The up lines are `Repair`s and re-encode to the same object; a refusal is
//! a `RepairRefused` whose `reason` re-encodes to the same code; the
//! `relinked` reply is checked as an object. The `meta` lines are
//! `meta.json`s, read with `About::of_meta` and `CwdId::of_meta`.

use microprotocol::file_session::{About, FileHash, FileId, MAX_CANDIDATES};
use microprotocol::repair::{CwdId, CwdProposal, Repair, RepairReason, RepairRefused, MAX_CHILDREN};
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/file-session-repair.jsonl");

fn lines() -> Vec<Value> {
    STREAM.lines().map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}"))).collect()
}

fn meta(step: &str) -> Value {
    let all = lines();
    let line = all.iter().find(|l| l["link"] == "meta" && l["step"] == step).unwrap_or_else(|| panic!("no meta step {step}"));
    line["meta"].clone()
}

fn refusals() -> Vec<RepairRefused> {
    lines().iter().filter(|l| l["dir"] == "down" && l["wire"]["type"] == "error").map(|l| {
        let refused: RepairRefused = serde_json::from_value(l["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {l}"));
        assert_eq!(serde_json::to_value(&refused).unwrap(), l["wire"], "re-encoded differently");
        refused
    }).collect()
}

#[test]
fn every_up_line_is_a_repair_that_re_encodes_the_same() {
    let mut seen = 0;
    for line in lines().iter().filter(|l| l["dir"] == "up") {
        let repair: Repair = serde_json::from_value(line["wire"].clone()).unwrap_or_else(|e| panic!("{e}: {line}"));
        assert_eq!(serde_json::to_value(&repair).unwrap(), line["wire"], "re-encoded differently");
        seen += 1;
    }
    assert!(seen > 0);
}

#[test]
fn each_refusal_carries_its_code_and_it_round_trips() {
    use RepairReason::*;
    let reasons: Vec<Option<RepairReason>> = refusals().iter().map(|r| r.reason).collect();
    assert_eq!(reasons,
               [Some(NotFound), Some(NotAnOrphan), Some(HeldElsewhere), Some(NoMatch), Some(SeveralMatches),
                Some(SearchLimit), None, Some(Proposed), Some(NotAnOrphan)],
               "the last is an older harness's: words only");
    for refused in refusals() {
        assert!(!refused.message.is_empty());
        assert_ne!(refused.reason, Some(Other), "a fixture's code is one this build knows");
    }
}

#[test]
fn a_repaired_orphan_is_live_again_at_the_new_path_and_keeps_its_hash() {
    let (orphan, repaired) = (About::of_meta(&meta("orphan")), About::of_meta(&meta("repaired")));
    assert_eq!(orphan.live_file(), None);
    assert_eq!(repaired.live_file(), Some("archive/notes.md"));
    let (About::File { file_id: Some(before), hash: Some(h0), .. }, About::File { file_id: Some(after), hash: Some(h1), .. }) =
        (&orphan, &repaired) else { panic!("both are file conversations with an id and a hash") };
    assert_eq!(h0, h1, "the hash is as of the last time the file was seen");
    assert!(h0.is_usable());
    assert_eq!(*h0, FileHash::sha256(&h0.value, 2048, "2026-11-13T23:15:00+11:00"));
    assert_eq!(before.volume, after.volume);
    assert_ne!(before.inode, after.inode, "a new ID for the file at its new place");
    assert_eq!(*after, FileId { device: 16777234, inode: 9140, volume: Some("8F2C0B6E-1D54-4C1E-9B7A-3A6E5D0C4F11".into()) });

    // the reply names the file the meta now has
    let all = lines();
    let reply = all.iter().find(|l| l["link"] == "repair" && l["wire"]["type"] == "relinked").unwrap();
    assert_eq!(reply["wire"]["path"], "archive/notes.md");
}

#[test]
fn candidates_are_listed_only_for_an_orphan_and_at_most_the_most() {
    let before = About::of_meta(&meta("ambiguous-before"));
    let after = About::of_meta(&meta("ambiguous-after"));
    assert!(before.candidates().is_empty());
    assert_eq!(after.candidates(), ["archive/draft.md", "drafts/copy of draft.md"]);
    assert!(after.candidates().len() <= MAX_CANDIDATES);
    // a refused repair changes nothing else
    let (mut a, b) = (meta("ambiguous-after"), meta("ambiguous-before"));
    a["about"].as_object_mut().unwrap().remove("candidates");
    assert_eq!(a, b);
}

#[test]
fn an_older_meta_without_the_new_fields_reads_as_before() {
    let before = About::of_meta(&meta("ambiguous-before"));
    assert!(matches!(before, About::File { orphaned: true, hash: Some(_), file_id: Some(FileId { volume: None, .. }), .. }));
    assert_eq!(CwdId::of_meta(&meta("orphan")), None);
}

#[test]
fn a_folder_conversation_records_its_folder_in_cwd_id() {
    let folder = meta("folder");
    assert_eq!(About::of_meta(&folder), About::Folder);
    let record = CwdId::of_meta(&folder).unwrap();
    assert_eq!(record.dir_id.inode, 4401);
    assert_eq!(record.children, ["a.md", "b.md", "c.md"]);
    assert!(record.children.len() <= MAX_CHILDREN);
    assert_eq!(serde_json::to_value(&record).unwrap(), folder["cwd_id"]);
    assert_eq!(CwdProposal::of_meta(&folder), None);
}

#[test]
fn a_gone_folder_is_proposed_a_folder_and_a_repaired_one_has_no_proposal() {
    let proposed = meta("folder-proposed");
    let proposal = CwdProposal::of_meta(&proposed).unwrap();
    assert_eq!(proposal.path, "archive/docs");
    assert_eq!(serde_json::to_value(&proposal).unwrap(), proposed["cwd_proposal"]);
    // the proposal is all that is new: nothing is changed until a relink
    let (mut rest, before) = (proposed.clone(), meta("folder"));
    rest.as_object_mut().unwrap().remove("cwd_proposal");
    assert_eq!(rest["cwd"], before["cwd"]);
    assert_eq!(rest["cwd_id"], before["cwd_id"]);

    let repaired = meta("folder-repaired");
    assert_eq!(CwdProposal::of_meta(&repaired), None);
    assert!(CwdId::of_meta(&repaired).is_some());
    let all = lines();
    let reply = all.iter().rfind(|l| l["link"] == "repair" && l["wire"]["type"] == "relinked").unwrap();
    assert_eq!(reply["wire"]["path"], "archive/docs");
}
