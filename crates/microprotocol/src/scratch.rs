//! Scratch microspaces (docs/scratch.md): ad hoc conversations, not tied to a
//! project. Every conversation lives in a microspace, so these do too: the
//! **scratch macrospace**, `$(user-state)/scratch/`, holds one **scratch
//! microspace**, `scratch/`, with its own `.microspace/`, where every start
//! (`fx-microharness --scratch [NAME]`, the macro harness's `scratch-new`) is
//! a new agent. The templates shipped here are written by miha and maha
//! alike. The frames between a front end and the macro harness (`scratch-new`
//! and its answers) are here too, for both sides, as `file_session`'s
//! `relink` is.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use microprotocol_util::clock::LocalTime;
use microprotocol_util::locations;

/// the scratch macrospace's folder, under `$(user-state)`
pub const DIR: &str = locations::SCRATCH_DIR;

/// MICA's flag: `fx-microharness --scratch [NAME]` makes a scratch
/// microspace (and, on first use, the scratch macrospace) and opens it
pub const FLAG: &str = "--scratch";

/// the folder name of the one scratch microspace
pub const WORD: &str = "scratch";

/// the scratch macrospace's `.macrospace/config.toml`, written on first use
pub const MACROSPACE_CONFIG: &str = include_str!("../scratch/macrospace-config.toml");

/// each scratch microspace's `.microspace/config.toml`: the microspace's
/// usual rules and no network rules of its own (the user's config decides)
pub const MICROSPACE_CONFIG: &str = include_str!("../scratch/config.toml");

/// each scratch microspace's `.microspace/AGENTS.md`: what a scratch space is
pub const AGENTS: &str = include_str!("../scratch/AGENTS.md");

/// the scratch macrospace: `$(user-state)/scratch/`
pub fn macrospace() -> PathBuf {
    locations::state_dir().join(DIR)
}

/// whether `microspace` is a scratch microspace of the scratch macrospace
/// `scratch`: a folder directly in it (links resolved where they exist). A
/// scratch microspace moved into a macrospace is one no longer
pub fn is_scratch_in(microspace: &Path, scratch: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let microspace = real(microspace);
    microspace.parent().is_some_and(|parent| parent == real(scratch))
        && microspace.file_name().is_some_and(|name| !name.to_string_lossy().starts_with('.'))
}

/// [`is_scratch_in`] the scratch macrospace: for MICA inside one, and for a
/// harness marking its rows
pub fn is_scratch(microspace: &Path) -> bool {
    is_scratch_in(microspace, &macrospace())
}

/// make the scratch macrospace, if it isn't yet: the folder and its
/// `.macrospace/config.toml` (left alone when there)
pub fn ensure_macrospace(scratch: &Path) -> io::Result<()> {
    let dotdir = scratch.join(locations::MACROSPACE_DOTDIR);
    std::fs::create_dir_all(&dotdir)?;
    let config = dotdir.join("config.toml");
    if !config.exists() {
        std::fs::write(config, MACROSPACE_CONFIG)?;
    }
    Ok(())
}

/// the folder of the shared scratch microspace that holds the scratch notes
pub const NOTES_DIR: &str = "notes";

/// a scratch note's file extension (markdown, so the viewer renders it)
pub const NOTE_EXT: &str = "md";

/// make the one scratch microspace (`scratch/scratch/`) in the scratch macrospace `scratch`, if need be:
/// the macrospace first ([`ensure_macrospace`]), then the folder with its `.microspace/config.toml`,
/// `.microspace/AGENTS.md` and `tmp/`, each **written only where missing** (an edited file is never
/// overwritten). Returns the microspace's path. A crash or a full disk between a template's creation and
/// its write leaves it empty or partial, and a later call does not repair it, as it never overwrites a file
pub fn ensure_microspace(scratch: &Path) -> io::Result<PathBuf> {
    ensure_macrospace(scratch)?;
    let folder = scratch.join(WORD);
    let dotdir = folder.join(locations::DEFAULT_DOTDIR);
    std::fs::create_dir_all(&dotdir)?;
    for (name, text) in [("config.toml", MICROSPACE_CONFIG), ("AGENTS.md", AGENTS)] {
        let file = dotdir.join(name);
        // create_new: written only where missing, and never over a file another maker is writing
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut f) => io::Write::write_all(&mut f, text.as_bytes())?,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    std::fs::create_dir_all(folder.join(locations::TMP_DIR))?;
    Ok(folder)
}

/// a scratch note's file name for `now`: the creation time as a conversation's stamp is written, local
/// with its offset, then `.md`: `2026-11-27-104512+0800.md`; `n` of 2 or more adds `-n` before the
/// extension (`2026-11-27-104512+0800-2.md`), for a second note in the same second
pub fn note_name(now: &LocalTime, n: u32) -> String {
    if n <= 1 {
        format!("{}.{NOTE_EXT}", now.stamp())
    } else {
        format!("{}-{n}.{NOTE_EXT}", now.stamp())
    }
}

/// the `notes/` folder of the scratch microspace in the scratch macrospace `scratch`
pub fn notes_dir(scratch: &Path) -> PathBuf {
    scratch.join(WORD).join(NOTES_DIR)
}

/// make a new, empty scratch note in the scratch macrospace `scratch` and return its path: the
/// macrospace and the scratch microspace if need be ([`ensure_microspace`]), the `notes/` folder, then the
/// file named by [`note_name`], with `-2`, `-3`, ... added when that name is taken. The file is made with
/// `create_new`, so it is the claim: two makers, in the same instant or not, never share a note, and an
/// existing note is never touched. Past [`NOTE_TRIES`] names in one second it gives up, `Refusal::Failed`
pub fn new_note(scratch: &Path, now: &LocalTime) -> Result<PathBuf, (Refusal, String)> {
    let failed = |e: io::Error| (Refusal::Failed, e.to_string());
    ensure_microspace(scratch).map_err(failed)?;
    let notes = notes_dir(scratch);
    std::fs::create_dir_all(&notes).map_err(failed)?;
    for n in 1..=NOTE_TRIES {
        let candidate = notes.join(note_name(now, n));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err((Refusal::Failed, format!("{NOTE_TRIES} notes already carry the name of this second")))
}

/// how many names `new_note` tries for one second before it gives up
pub const NOTE_TRIES: u32 = 10_000;

// ---------------------------------------------------------------------------
// the macro harness protocol's frames (front end to harness, and back)

/// make a scratch microspace and start an agent session on it, the
/// requester its first watcher: `{"type":"scratch-new","name":N}`, `name`
/// optional. Answered `scratch-made`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "scratch-new")]
pub struct ScratchNew {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// the answers, to the requester (each with its request's `req`, as the
/// harness's replies carry it)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Reply {
    /// made: the new microspace's `location` (its absolute path), its
    /// folder's `name`, and the agent `session` started on it
    ScratchMade { location: String, name: String, session: String },
    /// refused: nothing changed (but `failed`, whose `message` says how far
    /// it got)
    ScratchRefused { reason: Refusal, message: String },
}

/// why a scratch request was refused
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// `scratch-new`'s `name` is taken by an agent of the microspace
    Exists,
    /// `scratch-new`'s `name` makes no agent name
    BadName,
    /// a step failed on disk (the `message` names it)
    Failed,
    /// a reason this build doesn't know
    #[serde(other)]
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(hour: u32, minute: u32, second: u32) -> LocalTime {
        LocalTime { year: 2026, month: 11, day: 14, hour, minute, second, millis: 0, offset: 39600, epoch: 0 }
    }

    #[test]
    fn ensure_microspace_writes_the_templates_and_leaves_a_macrospace_config_alone() {
        let state = tempfile::tempdir().unwrap();
        let scratch = state.path().join(DIR);
        let one = ensure_microspace(&scratch).unwrap();
        assert_eq!(one.file_name().unwrap(), "scratch");
        assert_eq!(std::fs::read_to_string(scratch.join(".macrospace/config.toml")).unwrap(), MACROSPACE_CONFIG);
        assert_eq!(std::fs::read_to_string(one.join(".microspace/config.toml")).unwrap(), MICROSPACE_CONFIG);
        assert_eq!(std::fs::read_to_string(one.join(".microspace/AGENTS.md")).unwrap(), AGENTS);
        assert!(one.join("tmp").is_dir());
        assert!(is_scratch_in(&one, &scratch) && !is_scratch_in(&scratch, &scratch));
        assert!(!is_scratch_in(&one.join("tmp"), &scratch) && !is_scratch_in(&scratch.join(".macrospace"), &scratch));
        // a macrospace config of the human's own is left alone
        std::fs::write(scratch.join(".macrospace/config.toml"), "# mine\n").unwrap();
        ensure_microspace(&scratch).unwrap();
        assert_eq!(std::fs::read_to_string(scratch.join(".macrospace/config.toml")).unwrap(), "# mine\n");
    }

    #[test]
    fn a_note_is_named_by_its_time_with_a_counter_for_the_same_second() {
        assert_eq!(note_name(&at(10, 45, 12), 1), "2026-11-14-104512+1100.md");
        assert_eq!(note_name(&at(10, 45, 12), 0), "2026-11-14-104512+1100.md");
        assert_eq!(note_name(&at(10, 45, 12), 2), "2026-11-14-104512+1100-2.md");
        let west = LocalTime { offset: -(9 * 3600 + 1800), ..at(0, 5, 0) };
        assert_eq!(note_name(&west, 3), "2026-11-14-000500-0930-3.md");
    }

    #[test]
    fn new_note_makes_the_folders_and_an_empty_file_and_never_shares_one() {
        let state = tempfile::tempdir().unwrap();
        let scratch = state.path().join(DIR);
        let one = new_note(&scratch, &at(10, 45, 12)).unwrap();
        let two = new_note(&scratch, &at(10, 45, 12)).unwrap();
        let three = new_note(&scratch, &at(10, 45, 12)).unwrap();
        let later = new_note(&scratch, &at(10, 45, 13)).unwrap();
        let names: Vec<_> = [&one, &two, &three, &later].iter().map(|p| p.file_name().unwrap().to_str().unwrap().to_string()).collect();
        assert_eq!(names, ["2026-11-14-104512+1100.md", "2026-11-14-104512+1100-2.md", "2026-11-14-104512+1100-3.md", "2026-11-14-104513+1100.md"]);
        for note in [&one, &two, &three, &later] {
            assert_eq!(note.parent().unwrap(), scratch.join("scratch/notes"));
            assert_eq!(std::fs::read_to_string(note).unwrap(), "", "empty");
        }
        // the microspace is a whole one, not a bare folder
        assert_eq!(std::fs::read_to_string(scratch.join(".macrospace/config.toml")).unwrap(), MACROSPACE_CONFIG);
        assert_eq!(std::fs::read_to_string(scratch.join("scratch/.microspace/config.toml")).unwrap(), MICROSPACE_CONFIG);
        assert_eq!(std::fs::read_to_string(scratch.join("scratch/.microspace/AGENTS.md")).unwrap(), AGENTS);
        assert!(scratch.join("scratch/tmp").is_dir());
        assert!(is_scratch_in(&scratch.join("scratch"), &scratch) && !is_scratch_in(&notes_dir(&scratch), &scratch));
    }

    #[test]
    fn a_note_already_there_is_never_overwritten_and_edited_templates_are_left_alone() {
        let state = tempfile::tempdir().unwrap();
        let scratch = state.path().join(DIR);
        let one = new_note(&scratch, &at(9, 0, 0)).unwrap();
        std::fs::write(&one, "# my plan\n").unwrap();
        std::fs::write(scratch.join("scratch/.microspace/AGENTS.md"), "mine\n").unwrap();
        let two = new_note(&scratch, &at(9, 0, 0)).unwrap();
        assert_ne!(one, two);
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "# my plan\n");
        assert_eq!(std::fs::read_to_string(scratch.join("scratch/.microspace/AGENTS.md")).unwrap(), "mine\n");
    }

    #[test]
    fn many_makers_at_one_instant_each_get_their_own_note() {
        let state = tempfile::tempdir().unwrap();
        let scratch = state.path().join(DIR);
        let paths: Vec<PathBuf> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..12).map(|_| s.spawn(|| new_note(&scratch, &at(10, 45, 12)).unwrap())).collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut unique = paths.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 12, "{paths:?}");
        assert_eq!(std::fs::read_dir(notes_dir(&scratch)).unwrap().count(), 12);
    }

    #[test]
    fn a_note_cannot_be_made_where_the_folder_is_a_file() {
        let state = tempfile::tempdir().unwrap();
        let scratch = state.path().join(DIR);
        ensure_microspace(&scratch).unwrap();
        std::fs::write(notes_dir(&scratch), "in the way").unwrap();
        let (reason, message) = new_note(&scratch, &at(10, 0, 0)).unwrap_err();
        assert_eq!(reason, Refusal::Failed);
        assert!(!message.is_empty());
    }

    #[test]
    fn the_frames() {
        let new: ScratchNew = serde_json::from_value(json!({"type": "scratch-new"})).unwrap();
        assert_eq!(serde_json::to_value(&new).unwrap(), json!({"type": "scratch-new"}));
        let refused = Reply::ScratchRefused { reason: Refusal::Exists, message: "notes exists".into() };
        assert_eq!(serde_json::to_value(&refused).unwrap(),
                   json!({"type": "scratch-refused", "reason": "exists", "message": "notes exists"}));
        assert_eq!(serde_json::to_value(Refusal::Failed).unwrap(), json!("failed"));
        assert_eq!(serde_json::from_value::<Refusal>(json!("in-use")).unwrap(), Refusal::Other, "a dropped reason reads as unknown");
        assert_eq!(serde_json::from_value::<Refusal>(json!("too-big")).unwrap(), Refusal::Other);
    }
}
