//! The `viewer` session kind's frames (docs/viewer-protocol.md): a viewer
//! is a read-only view of one file, for the human. A sandboxed process
//! (`fx-microtoolbox --open-file-viewer`) reads the file and sends it down; the
//! macro harness relays the frames untouched, both ways; a front end draws
//! what it is sent and asks for the files the document links to.
//!
//! The same frames are JSON lines on the process's standard output
//! (`Event`) and standard input (`Input`), and ride in the harness
//! protocol's `event` and `input` payloads. Nothing here closes a viewer:
//! only a front end's `stop` of the session does.

use serde::{Deserialize, Serialize};

/// the harness protocol's session kind
pub const KIND: &str = "viewer";

/// how many bytes of the file one `viewer-content` (or `viewer-resource`)
/// frame carries at most, before base64: 1 MiB, so one big file can't hold
/// up a session's other traffic
pub const CHUNK_BYTES: u64 = 1024 * 1024;

/// the size cap: a larger file (or linked resource) isn't sent
pub const SIZE_CAP_BYTES: u64 = 50 * 1024 * 1024;

/// the `media_type` values the front ends have a viewer for; any other media
/// type goes to the catch-all viewer
pub const TYPE_PDF: &str = "application/pdf";
pub const TYPE_PNG: &str = "image/png";
pub const TYPE_JPEG: &str = "image/jpeg";
pub const TYPE_GIF: &str = "image/gif";
pub const TYPE_HEIC: &str = "image/heic";
pub const TYPE_TIFF: &str = "image/tiff";
pub const TYPE_WEBP: &str = "image/webp";
pub const TYPE_SVG: &str = "image/svg+xml";
pub const TYPE_HTML: &str = "text/html";
pub const TYPE_MARKDOWN: &str = "text/markdown";
/// a file whose type the process can't tell
pub const TYPE_UNKNOWN: &str = "application/octet-stream";

/// how many frames a file of `size` bytes is sent in: an empty file is one
/// frame with empty `data`
pub fn chunk_count(size: u64) -> u64 {
    size.div_ceil(CHUNK_BYTES).max(1)
}

/// the `start` request's `payload` for a viewer session
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Start {
    /// the file, relative to the start's `location`, `/`-separated
    pub path: String,
}

/// one frame down: process to harness to front ends (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Event {
    /// whether the file can be shown. Sent first, on every change, and in
    /// answer to a `viewer-refresh`; `ok` is followed by the content
    #[serde(rename = "viewer-state")]
    State {
        state: State,
        /// why not, for every state but `ok` (omitted when empty)
        #[serde(default, skip_serializing_if = "Detail::is_empty")]
        detail: Detail,
        /// the `viewer-refresh`'s that this answers (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one chunk of the file. Every chunk of one `seq` carries the same
    /// `path`, `media_type`, `size`, `sha256`, `modified` and `chunks`
    #[serde(rename = "viewer-content")]
    Content {
        /// which reading of the file this is: from 1, one more for each
        /// change sent; a refresh resends the current one under its `seq`
        seq: u64,
        /// the file, relative to the microspace root
        path: String,
        /// its media type (`TYPE_*`, or any other); not `type`, which
        /// names the frame
        media_type: String,
        /// the whole file's size in bytes
        size: u64,
        /// the whole file's SHA-256, as lower-case hex
        sha256: String,
        /// when the file was last modified (RFC 3339, with its offset)
        modified: String,
        /// this chunk's index, from 0, sent in order
        chunk: u64,
        /// how many chunks this `seq` has (1 or more)
        chunks: u64,
        /// the chunk's bytes: base64, the standard alphabet, padded
        data: String,
        /// the `viewer-refresh`'s that this answers (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// one chunk of a linked file a `viewer-resource-request` asked for
    #[serde(rename = "viewer-resource")]
    Resource {
        /// the request's
        id: String,
        /// the request's, as it was asked
        path: String,
        media_type: String,
        /// this chunk's index, from 0 (omitted when 0)
        #[serde(default, skip_serializing_if = "is_zero")]
        chunk: u64,
        /// how many chunks the resource has (omitted when 1)
        #[serde(default = "one", skip_serializing_if = "is_one")]
        chunks: u64,
        data: String,
        /// the request's (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// a `viewer-resource-request` that can't be served
    #[serde(rename = "viewer-resource-failed")]
    ResourceFailed {
        id: String,
        /// why: any state but `ok`
        reason: State,
        #[serde(default, skip_serializing_if = "Detail::is_empty")]
        detail: Detail,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// the answer to a `viewer-link-request`: the one file a wiki link
    /// names (`path`), the files it is ambiguous between (`matches`), or
    /// neither (missing)
    #[serde(rename = "viewer-link")]
    Link {
        /// the request's
        id: String,
        /// the request's, as it was asked
        target: String,
        /// the one match, relative to the microspace root (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        path: String,
        /// two or more matches, sorted, relative to the microspace root
        /// (omitted when empty)
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        matches: Vec<String>,
        /// the request's (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// a type this build does not know (a newer process): skipped
    #[serde(other, skip_serializing)]
    Unknown,
}

/// whether a file can be shown, and if not, why
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// it is being shown: its content follows, or has been sent
    Ok,
    /// there is no such file (deleted, or never there); it may come back
    Missing,
    /// the microspace's `[toolbox]` rules refuse it
    Refused,
    /// it is larger than the cap
    TooLarge,
    /// anything else that stops it being read (last: an unknown state from
    /// a newer sender reads as this)
    #[serde(other)]
    Error,
}

/// what goes with a state that isn't `ok`: each field only when known
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Detail {
    /// a sentence for the human
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    /// `refused`: the rule that refused it, as the sandbox words it
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rule: String,
    /// `too-large`: the file's size in bytes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// `too-large`: the cap in bytes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<u64>,
}

impl Detail {
    pub fn is_empty(&self) -> bool {
        *self == Detail::default()
    }
}

/// one frame up: front end to harness to process (`type`-tagged)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Input {
    /// a file the document links to
    #[serde(rename = "viewer-resource-request")]
    ResourceRequest {
        /// the front end's own, echoed on the answer
        id: String,
        /// relative to the document's folder, `/`-separated, as the
        /// document wrote it (percent-decoded); `..` parts are allowed, and
        /// the process refuses what leaves the microspace or its rules
        path: String,
        /// opaque, echoed on the answer, so a relay can route it to the
        /// watcher that asked (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// which file a wiki link names: the process resolves `target` by
    /// its unique path ending (docs/viewer-protocol.md)
    #[serde(rename = "viewer-link-request")]
    LinkRequest {
        /// the front end's own, echoed on the answer
        id: String,
        /// the link's file part, as written (percent-decoded, without `|label` or `#heading`)
        target: String,
        /// opaque, echoed on the answer (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
    /// send the state, and the content if there is any, again (a front end
    /// that joined late, or lost it)
    #[serde(rename = "viewer-refresh")]
    Refresh {
        /// opaque, echoed on the answer's frames (omitted when empty)
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tag: String,
    },
}

/// the `type` of every frame up, for a relay that admits only these
pub const INPUT_TYPES: [&str; 3] = ["viewer-resource-request", "viewer-link-request", "viewer-refresh"];

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn one() -> u64 {
    1
}

fn is_one(n: &u64) -> bool {
    *n == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_count_rounds_up_and_an_empty_file_is_one_chunk() {
        for (size, chunks) in [(0, 1), (1, 1), (CHUNK_BYTES, 1), (CHUNK_BYTES + 1, 2), (SIZE_CAP_BYTES, 50)] {
            assert_eq!(chunk_count(size), chunks, "{size}");
        }
    }

    #[test]
    fn the_short_forms_stay_short() {
        for line in [
            r#"{"type":"viewer-state","state":"ok"}"#,
            r#"{"type":"viewer-resource","id":"r1","path":"a.png","media_type":"image/png","data":""}"#,
            r#"{"type":"viewer-resource-failed","id":"r1","reason":"missing"}"#,
            r#"{"type":"viewer-link","id":"w1","target":"z/AAA.md"}"#,
        ] {
            let event: Event = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&event).unwrap(), line);
        }
        for line in [
            r#"{"type":"viewer-refresh"}"#,
            r#"{"type":"viewer-resource-request","id":"r1","path":"a.png"}"#,
            r#"{"type":"viewer-link-request","id":"w1","target":"z/AAA.md"}"#,
        ] {
            let input: Input = serde_json::from_str(line).unwrap();
            assert_eq!(serde_json::to_string(&input).unwrap(), line);
        }
    }

    #[test]
    fn a_newer_senders_lines_are_tolerated() {
        assert_eq!(serde_json::from_str::<Event>(r#"{"type":"viewer-outline","items":[]}"#).unwrap(), Event::Unknown);
        let state: Event = serde_json::from_str(r#"{"type":"viewer-state","state":"locked","detail":{"message":"x","why":1}}"#).unwrap();
        assert_eq!(
            state,
            Event::State { state: State::Error, detail: Detail { message: "x".into(), ..Detail::default() }, tag: String::new() }
        );
        // an unknown input is refused, not guessed at
        assert!(serde_json::from_str::<Input>(r#"{"type":"viewer-close"}"#).is_err());
    }
}
