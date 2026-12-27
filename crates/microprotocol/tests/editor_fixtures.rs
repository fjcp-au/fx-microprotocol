//! docs/fixtures/editor.jsonl round-trips through the serde types, and plays
//! as one editor session: every line decodes and re-encodes to the same
//! object, the stream holds every editor frame, state, role and origin, and
//! the text it builds (content, then each step of changes, a merge's
//! resolve) agrees with every revision, length and hash it states --- the
//! fixture a front end's decoder tests read can never drift from the wire
//! (docs/editor-protocol.md).

use std::collections::{BTreeSet, VecDeque};

use microprotocol_sandbox::config_tiers::sha256_hex;
use microprotocol::editor::{self, apply_changes, map_span, utf16_len, Change, Event, Input, Origin, Refusal, Role, Span, State};
use serde_json::Value;

const STREAM: &str = include_str!("../../../docs/fixtures/editor.jsonl");

/// the wire name of each frame (exhaustive: a new variant fails to compile
/// here until it is named --- then the fixture must show it too)
fn event_type(event: &Event) -> &'static str {
    match event {
        Event::State { .. } => "editor-state",
        Event::Content { .. } => "editor-content",
        Event::Changes { .. } => "editor-changes",
        Event::Saved { .. } => "editor-saved",
        Event::Merge { .. } => "editor-merge",
        Event::EditRefused { .. } => "editor-edit-refused",
        Event::Role { .. } => "editor-role",
        Event::Selection { .. } => "editor-selection",
        Event::Retargeted { .. } => "editor-retargeted",
        Event::Diagnostic { .. } => "diagnostic",
        Event::Refreshed { .. } => "editor-refreshed",
        Event::Unknown => panic!("a fixture decoded as Unknown"),
    }
}

fn input_type(input: &Input) -> &'static str {
    match input {
        Input::Edit { .. } => "editor-edit",
        Input::Save { .. } => "editor-save",
        Input::Resolve { .. } => "editor-resolve",
        Input::Refresh { .. } => "editor-refresh",
        Input::TakeOver { .. } => "editor-take-over",
        Input::Selection { .. } => "editor-selection",
        Input::Retarget { .. } => "editor-retarget",
    }
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Ok => "ok",
        State::Missing => "missing",
        State::Refused => "refused",
        State::ReadOnly => "read-only",
        State::NotText => "not-text",
        State::TooLarge => "too-large",
        State::Merging => "merging",
        State::SaveFailed => "save-failed",
        State::Error => "error",
    }
}

/// whole lines of `text`: `span` starts at a line's start and ends after a
/// `\n` or at the end
fn whole_lines(text: &str, from: u64, to: u64) -> bool {
    let at = |o: u64| editor::byte_index(text, o).unwrap();
    let (from, to) = (at(from), at(to));
    let starts = from == 0 || text.as_bytes()[from - 1] == b'\n';
    let ends = to == text.len() || to == from || text.as_bytes()[to - 1] == b'\n';
    starts && ends
}

/// one editor session, as a watcher sees it
#[derive(Default)]
struct Session {
    text: String,
    rev: u64,
    /// the writer's edits not yet confirmed or refused: (base_rev, changes, tag)
    pending: VecDeque<(u64, Vec<Change>, String)>,
    /// a chunked text being put together
    partial: String,
    /// the merge waiting: the disk's text and its sha256
    merge: Option<(String, String)>,
    /// a resolve's text, until its content arrives
    resolved: Option<String>,
    /// the selection, mapped through every step since it was set
    selection: Option<Span>,
    /// the file's path, from its content and then its moves
    path: String,
    /// a retarget not yet answered: (path, tag)
    retarget: Option<(String, String)>,
    /// a refresh whose answer hasn't ended: its tag
    refreshing: Option<String>,
}

impl Session {
    /// a chunk of a chunked text: the whole text once the last one is in
    fn chunk(&mut self, chunk: u64, chunks: u64, data: &str) -> Option<String> {
        if chunk == 0 {
            self.partial.clear();
        }
        self.partial.push_str(data);
        (chunk + 1 == chunks).then(|| std::mem::take(&mut self.partial))
    }

    fn down(&mut self, event: Event, at: &str) {
        match event {
            Event::State { state, detail, rev, saved_rev, .. } => {
                assert_eq!(state == State::Ok, detail.is_empty(), "{at}: a detail says why");
                assert!(saved_rev <= rev, "{at}");
                if self.text.is_empty() && self.rev == 0 {
                    self.rev = rev; // the opening state: its content follows
                }
                assert!(rev == 0 || rev == self.rev, "{at}: the state's rev is the text's");
                if state != State::Merging {
                    self.merge = None;
                }
            }
            Event::Refreshed { rev, tag } => {
                assert_eq!(self.refreshing.take(), Some(tag), "{at}: ends the refresh it answers");
                assert_eq!(rev, self.rev, "{at}: the text's rev, as the answer gave it");
            }
            Event::Retargeted { from, path, rev, tag } => {
                let (to, sent_tag) = self.retarget.take().unwrap_or_else(|| panic!("{at}: no retarget to answer"));
                assert_eq!((&from, &path, &tag), (&self.path, &to, &sent_tag), "{at}: from the old path to the asked one");
                assert_eq!(rev, self.rev, "{at}: a move keeps the revision");
                self.path = path;
            }
            Event::Content { rev, path, length, size, sha256, chunk, chunks, data, .. } => {
                self.path = path;
                let Some(text) = self.chunk(chunk, chunks, &data) else { return };
                assert_eq!(utf16_len(&text), length, "{at}");
                assert_eq!(editor::chunks(&text).len() as u64, chunks, "{at}");
                match self.resolved.take() {
                    Some(resolved) => {
                        assert_eq!((rev, &text), (self.rev + 1, &resolved), "{at}: a resolve is the next rev");
                        // saved at once: the content describes the file just written
                        assert_eq!((size, sha256), (text.len() as u64, sha256_hex(&text)), "{at}");
                    }
                    None => assert!(rev == self.rev || self.rev == 0, "{at}: content of the current rev"),
                }
                (self.text, self.rev) = (text, rev);
            }
            Event::Changes { rev, base_rev, changes, origin } => {
                assert_eq!((base_rev, rev), (self.rev, self.rev + 1), "{at}: one step from the current rev");
                if origin == Origin::Writer {
                    let (base, sent, _) = self.pending.pop_front().unwrap_or_else(|| panic!("{at}: no edit to confirm"));
                    assert_eq!((base, &sent), (base_rev, &changes), "{at}: the writer's edit, as it sent it");
                }
                self.text = apply_changes(&self.text, &changes).unwrap_or_else(|e| panic!("{at}: {e}"));
                self.rev = rev;
                self.selection = self.selection.map(|s| map_span(s, &changes));
            }
            Event::Selection { rev, selection, origin, tag } => {
                assert_eq!(rev, self.rev, "{at}: in the current rev's offsets");
                assert!(selection.from <= selection.to && selection.to <= utf16_len(&self.text), "{at}");
                if origin == Origin::Conversation {
                    // "show me" the text it just wrote: where the old selection went
                    assert_eq!(Some(selection), self.selection, "{at}: the selection, mapped through the edit");
                    assert_eq!(editor::byte_index(&self.text, selection.to).map(|b| &self.text[11..b]), Some("Hello, everyone"), "{at}");
                }
                assert!(tag.is_empty() || origin == Origin::Writer, "{at}: a refresh's repeats the writer's");
                self.selection = Some(selection);
            }
            Event::Saved { rev, sha256, .. } => {
                assert_eq!(rev, self.rev, "{at}");
                assert_eq!(sha256, sha256_hex(&self.text), "{at}: the file holds the text (LF, no BOM)");
            }
            Event::Merge { yours_rev, sha256, length, differences, chunk, chunks, data, .. } => {
                assert_eq!(yours_rev, self.rev, "{at}");
                let Some(disk) = self.chunk(chunk, chunks, &data) else { return };
                assert_eq!((utf16_len(&disk), sha256_hex(&disk)), (length, sha256.clone()), "{at}");
                assert!(!differences.is_empty(), "{at}");
                let (mut yours_at, mut disk_at) = (0, 0);
                for d in &differences {
                    assert!(yours_at <= d.yours.from && d.yours.from <= d.yours.to && disk_at <= d.disk.from && d.disk.from <= d.disk.to,
                            "{at}: in order, never overlapping: {d:?}");
                    assert!(whole_lines(&self.text, d.yours.from, d.yours.to) && whole_lines(&disk, d.disk.from, d.disk.to),
                            "{at}: whole lines: {d:?}");
                    (yours_at, disk_at) = (d.yours.to, d.disk.to);
                }
                self.merge = Some((disk, sha256));
            }
            Event::EditRefused { reason, base_rev, rev, tag } => {
                let (base, _, sent_tag) = self.pending.pop_front().unwrap_or_else(|| panic!("{at}: no edit to refuse"));
                assert_eq!((base, &sent_tag, rev), (base_rev, &tag, self.rev), "{at}: the edit's, and the text's rev");
                assert_eq!(reason == Refusal::Stale, base_rev != rev, "{at}: stale is a base_rev behind");
            }
            Event::Diagnostic { text, tag } => assert!(!text.is_empty() && !tag.is_empty(), "{at}: says why, to the frame refused"),
            Event::Role { .. } => {}
            Event::Unknown => unreachable!(),
        }
    }

    fn up(&mut self, input: Input, at: &str) {
        assert_eq!(input.harness_only(), matches!(input, Input::Retarget { .. }), "{at}: a front end never retargets");
        match input {
            Input::Edit { base_rev, changes, origin: None, tag } => self.pending.push_back((base_rev, changes, tag)),
            // the conversation's: no writer's queue; its confirmation is an `editor-changes` of its origin
            Input::Edit { origin, .. } => assert_eq!(origin, Some(Origin::Conversation), "{at}"),
            Input::Resolve { sha256, chunk, chunks, data, .. } => {
                let Some(text) = self.chunk(chunk, chunks, &data) else { return };
                let (_, merge_sha) = self.merge.as_ref().unwrap_or_else(|| panic!("{at}: no merge to resolve"));
                assert_eq!(&sha256, merge_sha, "{at}: names the merge it resolves");
                self.resolved = Some(text);
            }
            Input::Retarget { path, tag } => {
                self.retarget = Some((path, tag));
            }
            Input::Refresh { tag } => self.refreshing = Some(tag),
            Input::Save { .. } | Input::TakeOver { .. } | Input::Selection { .. } => {}
        }
    }
}

#[test]
fn the_editor_stream_round_trips_plays_and_is_complete() {
    let mut session = Session::default();
    let (mut events, mut inputs, mut states, mut roles, mut origins) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    for (n, line) in STREAM.lines().enumerate() {
        let at = format!("line {}", n + 1);
        let fixture: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{at}: {e}"));
        let wire = &fixture["wire"];
        match fixture["dir"].as_str().unwrap() {
            "down" => {
                let event: Event = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{at}: {e}"));
                assert_eq!(&serde_json::to_value(&event).unwrap(), wire, "{at}: re-encoded differently");
                assert_eq!(event_type(&event), wire["type"], "{at}");
                events.insert(event_type(&event));
                match &event {
                    Event::State { state, .. } => states.insert(state_name(*state)),
                    Event::Role { role } => roles.insert(*role == Role::Writer),
                    Event::Changes { origin, .. } => origins.insert(format!("{origin:?}")),
                    _ => true,
                };
                session.down(event, &at);
            }
            "up" => {
                let input: Input = serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{at}: {e}"));
                assert_eq!(&serde_json::to_value(&input).unwrap(), wire, "{at}: re-encoded differently");
                assert_eq!(input_type(&input), wire["type"], "{at}");
                inputs.insert(input_type(&input));
                session.up(input, &at);
            }
            other => panic!("{at}: dir is down or up: {other}"),
        }
    }
    assert!(session.pending.is_empty(), "every edit confirmed or refused");
    assert!(session.retarget.is_none() && session.refreshing.is_none(), "every retarget and refresh answered");
    assert_eq!(session.path, "docs/meeting-notes.md", "the file followed");
    assert_eq!(events.len(), 11, "every down frame: {events:?}");
    assert_eq!(inputs.len(), 7, "every up frame: {inputs:?}");
    assert_eq!(states.len(), 9, "every state: {states:?}");
    assert_eq!((roles.len(), origins.len()), (2, 3), "both roles and every origin: {origins:?}");
}
