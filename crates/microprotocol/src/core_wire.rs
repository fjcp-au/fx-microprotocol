//! The core protocol: microharness and a core (fx-microloop, fx-microclaude),
//! one JSON object per line on the core's stdio.
//!
//! microharness owns the human side --- the REPL, gates, conversations, config
//! --- and spawns one core per conversation; the core owns the agent loop and
//! the model's context; the agent writes the conversation record (segments,
//! docs/segment-format.md) from what the core reports. Tools are not on this link: the core reaches the toolbox
//! over MCP on a Unix socket (see crates/mica-toolbox/src/serve.rs).
//!
//! ```text
//! microharness -> core
//!   {"type": "load", "entries": [Entry]}         first: the current segment's entries
//!   {"type": "configure", "config": CoreConfig}   after load, and again on a provider change
//!   {"type": "submit", "text": "...",             a user message (its entry already written); runs a turn.
//!    "context"?: "..."}                          `context`: the harness's environment lines (session, file/editor,
//!                                                  now, cwd) joined by newlines, without any tag; omitted when there
//!                                                  are none. The same string is on the `user` entry (`Entry::context`);
//!                                                  the core sends it to the model apart from `text`
//!                                                  (`context::turn_context_text`)
//!   {"type": "resend"}                            run a turn on the conversation as it stands
//!   {"type": "append", "text": "..."}             a `$$` run's text (its entry already written), for the next turn
//!   {"type": "compact",                           compact now; `account`? (since v8.35.0): the Claude
//!    "account"?: "name"}                          account to compact under, for a core claiming `compact-account`
//!   {"type": "interrupt"}                         cut the running turn short
//!   {"type": "yield"}                             end the turn once the current tool results are in
//! core -> microharness
//!   {"type": "ready", "messages": N, "status": Status,   after the first configure; `protocol`: the
//!    "protocol": CORE_PROTOCOL}                           core's version (the agent refuses a mismatch)
//!   {"type": "ui", "event": ui_events::Event}             forwarded to the front end as is
//!   {"type": "tool_use", "id": "...", "name": "..."}      a tool call the model made (its MCP
//!                                                         call carries the same id)
//!   {"type": "status", "status": Status}                  after an append or a compaction
//!   {"type": "entry", "entry": Entry}                    an assistant, tool_call or tool_result entry,
//!                                                         no seq: the agent assigns it and appends it
//!   {"type": "retract", "kind": "user", "reason": "..."}  the latest in-context entry of kind is withdrawn
//!   {"type": "compacted", "summary": "...", "kept": N,    the core compacted, keeping its last N context
//!    "pre_tokens"?: N, "post_tokens"?: N,                 messages: the agent opens the next segment
//!    "usage"?: CompactionUsage}
//!   {"type": "turn_end", "outcome": "answered" | "failed" | "interrupted" | "yielded",
//!                        "status": Status, "limit"?: limits::Limit}    `limit` (since v6.6.0): a `failed` turn
//!                                                  stopped by a usage limit; see `TurnEnd`
//!   {"type": "fatal", "error": "..."}                     the core is exiting
//! ```
//!
//! A core is spawned with `--conversation DIR --socket PATH --session-log PATH`
//! (plus its own flags), the toolbox token in MICA_TOOLBOX_TOKEN. It reads
//! and writes no conversation file: its context comes from `load`, built
//! with the shared rule (`crate::context`), and it reports what the model did.
//! Specified in docs/core-design.md, "Core protocol" (its version: the
//! "Version" bullet, `CORE_PROTOCOL` below).

use serde::{Deserialize, Serialize};

use crate::entry::Entry;
use crate::ApiProvider;

/// the core protocol's version (2: `ApiProvider.anthropic_thinking`; 3: the
/// conversation record --- `load`, `entry`, `retract`, `compacted`)
pub const CORE_PROTOCOL: i64 = 3;

/// harness -> core: a user message, its `user` entry already written. A
/// core that does not know `context` or `origin` ignores it (additive within
/// protocol 3); the model's content is `context::user_content(text, context,
/// origin)`, built by the one function so the cores cannot drift
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "submit")]
pub struct Submit {
    pub text: String,
    /// the harness's own lines, apart from `text`; omitted when empty
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// where the line came from (`ui_events::ORIGIN_*`), the entry's `origin`;
    /// omitted when the human typed it (docs/line-origin.md, docs/turn-context.md)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// (since the next release) tool outputs the human saw, for the model to read in this turn's
    /// context, as the `user` entry's `direct_output` (`Entry::direct_output`); omitted when
    /// empty (docs/tool-output.md, "Direct output")
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub direct_output: Vec<crate::entry::DirectOutput>,
    /// (since v8.21.0) the mail the nudge carried, for the model to read in this turn's
    /// context as data, as the `user` entry's `mail` (`Entry::mail`); omitted when empty, and an
    /// older core ignores it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mail: Vec<crate::entry::Mail>,
    /// (since v8.22.0) the instruction files this turn's context carries, as the `user` entry's
    /// `instructions` (`Entry::instructions`); omitted when empty, and an older core ignores it
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instructions: Vec<crate::entry::Instructions>,
}

/// (since the next release) what the compaction request itself cost, as `Compacted::usage` carries it; every field
/// optional, as for `ui_events::Event::Usage`
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactionUsage {
    /// prompt tokens whole (input + cache read + cache created)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<i64>,
    /// tokens served from the prompt cache
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read: Option<i64>,
    /// tokens written to the prompt cache
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_created: Option<i64>,
    /// completion tokens whole
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<i64>,
    /// hidden reasoning tokens, when the provider splits them out
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<i64>,
    /// whole-request latency, whole milliseconds
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_ms: Option<i64>,
}

impl Submit {
    /// a submission; an empty `context` is none
    pub fn new(text: &str, context: &str) -> Self {
        Self { text: text.into(), context: (!context.is_empty()).then(|| context.into()), origin: None, direct_output: Vec::new(), mail: Vec::new(), instructions: Vec::new() }
    }

    /// the model's `content` for this turn, from every field: `context`, `origin`, `direct_output`, `mail` and
    /// `instructions` (since v8.23.0). Both cores call it, so none drops a field the other uses; a core
    /// that calls it may claim `FEATURE_INSTRUCTIONS`
    pub fn content(&self) -> serde_json::Value {
        crate::context::user_content_full(&self.text, self.context.as_deref(), self.origin.as_deref(), &self.direct_output, &self.mail, &self.instructions)
    }

    /// this submission carrying `instructions`
    pub fn with_instructions(mut self, files: Vec<crate::entry::Instructions>) -> Self {
        self.instructions = files;
        self
    }

    /// this submission carrying `mail`
    pub fn with_mail(mut self, mail: Vec<crate::entry::Mail>) -> Self {
        self.mail = mail;
        self
    }

    /// this submission carrying `direct_output`
    pub fn with_direct_output(mut self, copies: Vec<crate::entry::DirectOutput>) -> Self {
        self.direct_output = copies;
        self
    }

    /// this submission carrying `origin`; an empty one leaves it as it is
    pub fn with_origin(mut self, origin: &str) -> Self {
        self.origin = (!origin.is_empty()).then(|| origin.into());
        self
    }

    pub fn from_line(message: &serde_json::Value) -> Option<Self> {
        serde_json::from_value(message.clone()).ok()
    }
}

/// agent -> core, once, after spawn and before the first `configure`: the
/// current segment's entries, header left out, in file order, uncapped
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "load")]
pub struct Load {
    pub entries: Vec<Entry>,
}

/// agent -> core: compact now (`{"type":"compact"}` until now, a bare line a core reads by its `type`)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "compact")]
pub struct Compact {
    /// (since v8.35.0) the Claude account name to compact under. Sent only to a core that claims
    /// [`FEATURE_COMPACT_ACCOUNT`]. A core running under `account` compacts as before; one running under
    /// another fails the compaction (no `compacted`, no respawn). Omitted, the core reads the active
    /// account as before (docs/core-protocol.md, "compact")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

impl Compact {
    /// a compaction under whichever account the core finds active
    pub fn new() -> Self {
        Compact::default()
    }

    /// a compaction naming the account to compact under
    pub fn with_account(account: &str) -> Self {
        Compact { account: Some(account.into()) }
    }

    /// an agent line, when it is a `compact`
    pub fn from_line(message: &serde_json::Value) -> Option<Self> {
        (message.get("type").and_then(serde_json::Value::as_str) == Some("compact"))
            .then(|| serde_json::from_value(message.clone()).ok())
            .flatten()
    }
}

/// core -> agent: what the model did, for the agent to record
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Record {
    /// an `assistant` (with its `tool_call`s right after it, before any tool
    /// runs) or a final `tool_result`; no `seq`
    Entry { entry: Entry },
    /// the latest in-context entry of `kind` (today always `user`) is withdrawn
    Retract { kind: String, reason: String },
    /// the core switched to a compacted context, keeping its last `kept`
    /// context messages (counted by the shared rule); entries after this go
    /// into the new segment
    Compacted {
        summary: String,
        kept: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pre_tokens: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        post_tokens: Option<i64>,
        /// (since the next release) what the compaction request cost; omitted when the core doesn't say
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<CompactionUsage>,
    },
}

impl Record {
    /// a core line, when it is one of the record messages
    pub fn from_line(message: &serde_json::Value) -> Option<Self> {
        match message.get("type").and_then(serde_json::Value::as_str) {
            Some("entry" | "retract" | "compacted") => serde_json::from_value(message.clone()).ok(),
            _ => None,
        }
    }
}

/// core -> agent, once, after the first `configure`: the conversation's
/// context size and status, and the core's protocol version
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "ready")]
pub struct Ready {
    pub messages: usize,
    pub status: Status,
    /// the core's `CORE_PROTOCOL`. The agent refuses a core whose `ready`
    /// names a different version (a `ready` without one does not decode)
    pub protocol: i64,
    /// (since v8.23.0) what the core claims to do beyond protocol 3, by name (`FEATURE_*`); omitted when
    /// empty. A core claims a feature only once it uses the code that does it: its pin of this crate says what it
    /// can decode, not what it acts on. An older core sends none, and an older agent ignores the key
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
}

/// the core builds each turn's content with `Submit::content`, so it carries the `instructions` and the `mail`
/// of a submit, and not only its `direct_output`
pub const FEATURE_INSTRUCTIONS: &str = "instructions";

/// (since the release after v8.26.0) a core claims it once its seed applies a key's diff chain
/// (`instructions_diff::apply_diff`) and its turns render diff blocks. The agent sends a diff block only to a core that
/// claims it, and a whole block otherwise: a core that doesn't would show a diff as the file's whole text
pub const FEATURE_INSTRUCTIONS_DIFF: &str = "instructions-diff";

/// (since v8.35.0) a core claims it once a `compact` that names an `account` is honoured as
/// [`Compact::account`] says. The agent sends `account` only to a core that claims it, and skips the
/// pre-switch compaction for one that doesn't (docs/core-protocol.md, "compact")
pub const FEATURE_COMPACT_ACCOUNT: &str = "compact-account";

/// (since v8.37.0) a core claims it once it reads [`CoreConfig::deferred_tools`]: when the agent says
/// it sends the `deferred-tools` piece, the core freezes `find-tools`' description. The agent's first `configure` says
/// it; a `ready` without this claim makes it send `configure` again without the piece, and the old core keeps the list
/// in the description (docs/core-protocol.md)
pub const FEATURE_DEFERRED_TOOLS: &str = "deferred-tools";

impl Ready {
    /// this build's `ready`: it names this build's `CORE_PROTOCOL`, and claims no feature
    pub fn new(messages: usize, status: Status) -> Self {
        Ready { messages, status, protocol: CORE_PROTOCOL, features: Vec::new() }
    }

    /// this `ready` claiming `features`
    pub fn with_features(mut self, features: &[&str]) -> Self {
        self.features = features.iter().map(|f| f.to_string()).collect();
        self
    }

    /// the core claims `feature`
    pub fn claims(&self, feature: &str) -> bool {
        self.features.iter().any(|f| f == feature)
    }

    /// a core line, when it is a `ready`
    pub fn from_line(message: &serde_json::Value) -> Option<Self> {
        (message.get("type").and_then(serde_json::Value::as_str) == Some("ready"))
            .then(|| serde_json::from_value(message.clone()).ok())
            .flatten()
    }

    /// the core speaks this build's version
    pub fn speaks_this_protocol(&self) -> bool {
        self.protocol == CORE_PROTOCOL
    }
}

/// what microharness tells a core about the session (it owns the config)
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CoreConfig {
    /// the micro core's provider, api key included; None (or absent) for
    /// cores that bring their own
    #[serde(default)]
    pub provider: Option<ApiProvider>,
    /// the system prompt, rules and skills included
    pub system_prompt: String,
    /// the prompt-token threshold that triggers compaction
    pub compact_at: i64,
    /// how many recent messages compaction keeps verbatim
    pub keep_recent: usize,
    /// (since the next release) the agent's folder name, for the core to copy into each usage-log row; omitted when
    /// unknown, and an older core ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// (since v8.37.0) true when the agent sends the deferred-tools list as the `deferred-tools`
    /// piece of its `instructions`: a core that claims [`FEATURE_DEFERRED_TOOLS`] then freezes `find-tools`'
    /// description and leaves the list to the piece. Omitted when false, and an older core ignores it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deferred_tools: bool,
    /// (since the release after v8.46.0) the most cache points a core marks on a new session's first message
    /// (`context::mark_cache_points`): the provider key `prompt-cache-points`, 0 to 2. Omitted when unset, so each core
    /// keeps its own default; an older core ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_points: Option<u8>,
    /// (since the next release) text each core adds to its compaction summary prompt: the config key
    /// `[agent.context] compact-instructions`. None, and left out, when the key is empty; an older core ignores it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compact_instructions: Option<String>,
}

/// how a turn ended (`TurnEnd::outcome`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Answered,
    /// the turn failed; a `limit` beside it says it was a usage limit
    Failed,
    Interrupted,
    Yielded,
    /// an outcome this build doesn't know
    #[default]
    #[serde(other)]
    Other,
}

/// core -> agent: the turn ended (docs/core-protocol.md). Since v6.6.0 a turn
/// that failed because a usage limit stopped it carries `limit`: `outcome`
/// stays `failed`, so a reader that doesn't know `limit` does what it did
/// before (docs/limits.md)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename = "turn_end")]
pub struct TurnEnd {
    #[serde(default)]
    pub outcome: Outcome,
    #[serde(default)]
    pub status: Status,
    /// what stopped the turn, with a `failed` outcome (omitted otherwise)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<crate::limits::Limit>,
}

/// the conversation's state, as the prompt needs it
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// how far the conversation is toward the compaction threshold
    pub percent: i64,
    /// a bare Enter has something to resend (the last turn did not end in an answer)
    pub resendable: bool,
    /// the core's compaction threshold, in tokens: the denominator of `percent`
    /// (docs/context-status.md); left out when the core gives none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compacts_at: Option<i64>,
    /// what the core adds to every request beyond the system prompt and tools
    /// the harness gives it, in tokens (docs/context-tokens.md); left out when none
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overhead_tokens: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_3_messages() {
        let load = Load { entries: vec![Entry::parse(r#"{"kind":"user","seq":2,"at":"a","text":"hi"}"#).unwrap()] };
        let line = serde_json::to_string(&load).unwrap();
        assert_eq!(line, r#"{"type":"load","entries":[{"kind":"user","seq":2,"at":"a","text":"hi"}]}"#);
        assert_eq!(serde_json::from_str::<Load>(&line).unwrap(), load);
        for line in [
            json!({"type": "entry", "entry": {"kind": "assistant", "at": "a", "text": "", "calls": 1}}),
            json!({"type": "retract", "kind": "user", "reason": "the model produced no content"}),
            json!({"type": "compacted", "summary": "s", "kept": 4, "pre_tokens": 182000, "post_tokens": 23000}),
            json!({"type": "compacted", "summary": "s", "kept": 0}),
            json!({"type": "compacted", "summary": "s", "kept": 2, "usage": {"input": 9000, "cache_read": 8000, "cache_created": 1000, "output": 700}}),
        ] {
            let record = Record::from_line(&line).unwrap();
            assert_eq!(serde_json::to_value(&record).unwrap(), line);
        }
        assert_eq!(Record::from_line(&json!({"type": "ui"})), None);
        assert_eq!(Record::from_line(&json!({"type": "compacted"})), None);
    }

    #[test]
    fn submit_carries_an_optional_context_that_is_left_out_when_none() {
        let plain = Submit::new("hi", "");
        let line = serde_json::to_value(&plain).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "hi"}));
        assert_eq!(Submit::from_line(&line), Some(plain));
        let with = Submit::new("hi", "[now: 1]\n[cwd: $/]");
        let line = serde_json::to_value(&with).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "hi", "context": "[now: 1]\n[cwd: $/]"}));
        assert_eq!(Submit::from_line(&line), Some(with));
        // an origin rides beside them, left out when none, and an older core's submit reads as none
        let nudge = Submit::new("check your macromail", "[now: 1]").with_origin("mail");
        let line = serde_json::to_value(&nudge).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "check your macromail", "context": "[now: 1]", "origin": "mail"}));
        assert_eq!(Submit::from_line(&line), Some(nudge));
        assert_eq!(Submit::new("hi", "").with_origin("").origin, None);
        assert_eq!(Submit::from_line(&json!({"type": "submit", "text": "hi"})).unwrap().origin, None);
        assert_eq!(Submit::from_line(&json!({"type": "resend"})), None);
        assert_eq!(Submit::from_line(&json!({"type": "submit"})), None);
    }

    #[test]
    fn core_config_carries_an_optional_agent_name() {
        let line = json!({"provider": null, "system_prompt": "p", "compact_at": 1, "keep_recent": 2});
        let bare: CoreConfig = serde_json::from_value(line.clone()).unwrap();
        assert_eq!(bare.agent, None);
        assert_eq!(serde_json::to_value(&bare).unwrap().get("agent"), None);
        let named = CoreConfig { agent: Some("engineer".into()), ..bare };
        let back: CoreConfig = serde_json::from_value(serde_json::to_value(&named).unwrap()).unwrap();
        assert_eq!(back.agent.as_deref(), Some("engineer"));
    }

    #[test]
    fn core_config_carries_an_optional_cache_point_limit() {
        let line = json!({"provider": null, "system_prompt": "p", "compact_at": 1, "keep_recent": 2});
        let bare: CoreConfig = serde_json::from_value(line).unwrap();
        assert_eq!(bare.cache_points, None);
        assert_eq!(serde_json::to_value(&bare).unwrap().get("cache_points"), None);
        let zero = CoreConfig { cache_points: Some(0), ..bare };
        let v = serde_json::to_value(&zero).unwrap();
        assert_eq!(v["cache_points"], json!(0));
        assert_eq!(serde_json::from_value::<CoreConfig>(v).unwrap().cache_points, Some(0));
    }

    #[test]
    fn core_config_carries_optional_compact_instructions() {
        let line = json!({"provider": null, "system_prompt": "p", "compact_at": 1, "keep_recent": 2});
        let bare: CoreConfig = serde_json::from_value(line).unwrap();
        assert_eq!(bare.compact_instructions, None);
        assert_eq!(serde_json::to_value(&bare).unwrap().get("compact_instructions"), None);
        let with = CoreConfig { compact_instructions: Some("keep the file list".into()), ..bare };
        let v = serde_json::to_value(&with).unwrap();
        assert_eq!(v["compact_instructions"], json!("keep the file list"));
        let back: CoreConfig = serde_json::from_value(v).unwrap();
        assert_eq!(back.compact_instructions.as_deref(), Some("keep the file list"));
    }

    #[test]
    fn core_config_says_when_the_agent_sends_the_deferred_tools_piece() {
        let line = json!({"provider": null, "system_prompt": "p", "compact_at": 1, "keep_recent": 2});
        let bare: CoreConfig = serde_json::from_value(line).unwrap();
        assert!(!bare.deferred_tools);
        assert_eq!(serde_json::to_value(&bare).unwrap().get("deferred_tools"), None);
        let on = CoreConfig { deferred_tools: true, ..bare };
        assert_eq!(serde_json::to_value(&on).unwrap()["deferred_tools"], json!(true));
        let ready = Ready::new(2, Status { percent: 4, ..Default::default() }).with_features(&[FEATURE_DEFERRED_TOOLS]);
        assert!(Ready::from_line(&serde_json::to_value(&ready).unwrap()).unwrap().claims(FEATURE_DEFERRED_TOOLS));
    }

    #[test]
    fn submit_carries_direct_output_that_is_left_out_when_empty() {
        use crate::entry::DirectOutput;
        let copy = DirectOutput { call: "toolu_1".into(), tool: "run-shell".into(), id: "k3f9q2c1".into(), text: "ok\n".into() };
        let with = Submit::new("hi", "[now: 1]").with_direct_output(vec![copy]);
        let line = serde_json::to_value(&with).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "hi", "context": "[now: 1]",
                                "direct_output": [{"call": "toolu_1", "tool": "run-shell", "id": "k3f9q2c1", "text": "ok\n"}]}));
        assert_eq!(Submit::from_line(&line), Some(with));
        let none = serde_json::to_value(Submit::new("hi", "").with_direct_output(vec![])).unwrap();
        assert_eq!(none, json!({"type": "submit", "text": "hi"}));
        assert!(Submit::from_line(&json!({"type": "submit", "text": "hi"})).unwrap().direct_output.is_empty());
    }

    #[test]
    fn submit_carries_instruction_files_that_are_left_out_when_empty() {
        use crate::entry::Instructions;
        let f = Instructions { id: "user-memory".into(), level: "user".into(), path: "$(user-config)/MEMORY.md".into(), text: "- a".into(), ..Default::default() };
        let with = Submit::new("check", "").with_instructions(vec![f]);
        let line = serde_json::to_value(&with).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "check", "instructions": [{"id": "user-memory", "level": "user", "path": "$(user-config)/MEMORY.md", "text": "- a"}]}));
        assert_eq!(Submit::from_line(&line), Some(with));
        assert_eq!(serde_json::to_value(Submit::new("check", "").with_instructions(vec![])).unwrap(), json!({"type": "submit", "text": "check"}));
        assert!(Submit::from_line(&json!({"type": "submit", "text": "hi"})).unwrap().instructions.is_empty());
    }

    #[test]
    fn submit_carries_mail_that_is_left_out_when_empty() {
        use crate::entry::Mail;
        let m = Mail { id: "20261206145547-mitp-mitp".into(), text: "hi".into() };
        let with = Submit::new("check", "").with_mail(vec![m]);
        let line = serde_json::to_value(&with).unwrap();
        assert_eq!(line, json!({"type": "submit", "text": "check", "mail": [{"id": "20261206145547-mitp-mitp", "text": "hi"}]}));
        assert_eq!(Submit::from_line(&line), Some(with));
        assert_eq!(serde_json::to_value(Submit::new("check", "").with_mail(vec![])).unwrap(), json!({"type": "submit", "text": "check"}));
        assert!(Submit::from_line(&json!({"type": "submit", "text": "hi"})).unwrap().mail.is_empty());
    }

    #[test]
    fn a_submits_content_holds_every_field() {
        use crate::entry::{DirectOutput, Instructions, Mail};
        let submit = Submit::new("check", "[now: 1]")
            .with_origin("mail")
            .with_direct_output(vec![DirectOutput { tool: "t".into(), call: "c".into(), id: "d".into(), text: "out".into() }])
            .with_mail(vec![Mail { id: "m1".into(), text: "hi".into() }])
            .with_instructions(vec![Instructions { id: "user-memory".into(), level: "user".into(), path: "$(user-config)/MEMORY.md".into(), text: "- a".into(), ..Default::default() }]);
        let text = submit.content().to_string();
        for want in ["[harness: check]", "<instructions id=", "[now: 1]", "<direct-output call=", "<macromail id="] {
            assert!(text.contains(want), "{want}: {text}");
        }
        // no extras is the plain content of today
        assert_eq!(Submit::new("hi", "[now: 1]").content(), crate::context::user_content("hi", Some("[now: 1]"), None));
        assert_eq!(Submit::new("hi", "").content(), serde_json::json!("hi"));
    }

    #[test]
    fn ready_may_claim_features_and_leaves_them_out_when_none() {
        let status = Status { percent: 4, ..Default::default() };
        let none = serde_json::to_value(Ready::new(2, status)).unwrap();
        assert!(none.get("features").is_none());
        let ready = Ready::new(2, status).with_features(&[FEATURE_INSTRUCTIONS]);
        let line = serde_json::to_value(&ready).unwrap();
        assert_eq!(line["features"], json!(["instructions"]));
        let back = Ready::from_line(&line).unwrap();
        assert!(back.claims(FEATURE_INSTRUCTIONS) && !back.claims("other"));
        assert!(!Ready::from_line(&none).unwrap().claims(FEATURE_INSTRUCTIONS));
    }

    #[test]
    fn compact_names_an_account_only_when_it_has_one() {
        let plain = serde_json::to_value(Compact::new()).unwrap();
        assert_eq!(plain, json!({"type": "compact"}));
        let named = serde_json::to_value(Compact::with_account("work")).unwrap();
        assert_eq!(named, json!({"type": "compact", "account": "work"}));
        assert_eq!(Compact::from_line(&named), Some(Compact::with_account("work")));
        assert_eq!(Compact::from_line(&plain), Some(Compact::new()));
        assert_eq!(Compact::from_line(&json!({"type": "yield"})), None);
        let ready = Ready::new(2, Status { percent: 4, ..Default::default() }).with_features(&[FEATURE_COMPACT_ACCOUNT]);
        assert!(Ready::from_line(&serde_json::to_value(&ready).unwrap()).unwrap().claims("compact-account"));
    }

    #[test]
    fn a_core_claims_diffs_apart_from_instructions() {
        let status = Status { percent: 4, ..Default::default() };
        let ready = Ready::new(2, status).with_features(&[FEATURE_INSTRUCTIONS_DIFF]);
        let back = Ready::from_line(&serde_json::to_value(&ready).unwrap()).unwrap();
        assert!(back.claims(FEATURE_INSTRUCTIONS_DIFF) && !back.claims(FEATURE_INSTRUCTIONS));
        let plain = Ready::new(2, status).with_features(&[FEATURE_INSTRUCTIONS]);
        assert!(!plain.claims(FEATURE_INSTRUCTIONS_DIFF));
    }

    #[test]
    fn status_carries_the_threshold_and_overhead_only_when_given() {
        let bare = serde_json::to_value(Status { percent: 4, ..Default::default() }).unwrap();
        assert_eq!(bare, json!({"percent": 4, "resendable": false}));
        let full = Status { percent: 0, resendable: false, compacts_at: Some(100000), overhead_tokens: Some(1600) };
        let wire = serde_json::to_value(full).unwrap();
        assert_eq!(wire, json!({"percent": 0, "resendable": false, "compacts_at": 100000, "overhead_tokens": 1600}));
        assert_eq!(serde_json::from_value::<Status>(wire).unwrap(), full);
        let old: Status = serde_json::from_value(bare).unwrap();
        assert_eq!((old.compacts_at, old.overhead_tokens), (None, None));
    }

    #[test]
    fn ready_names_the_protocol_and_a_ready_without_one_is_not_a_ready() {
        let status = Status { percent: 4, ..Default::default() };
        let ready = Ready::new(2, status);
        let line = serde_json::to_value(&ready).unwrap();
        assert_eq!(line, json!({"type": "ready", "messages": 2, "status": {"percent": 4, "resendable": false},
                                "protocol": CORE_PROTOCOL}));
        assert_eq!(Ready::from_line(&line), Some(ready.clone()));
        assert!(ready.speaks_this_protocol());
        // a ready with no protocol does not decode
        assert_eq!(Ready::from_line(&json!({"type": "ready", "messages": 0, "status": {"percent": 0, "resendable": false}})), None);
        let other = Ready { protocol: CORE_PROTOCOL + 1, ..ready.clone() };
        assert!(!other.speaks_this_protocol());
        assert_eq!(Ready::from_line(&json!({"type": "status", "status": {"percent": 0, "resendable": false}})), None);
        assert_eq!(Ready::from_line(&json!({"type": "ready"})), None);
    }
}
