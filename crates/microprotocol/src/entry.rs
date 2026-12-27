//! The conversation record's entries (docs/segment-format.md, "Entries"):
//! one JSON object per segment line. An `Entry` is the object itself, so a
//! copy is byte-for-byte the original and a field this build does not know
//! survives; `Body` is its typed view, parsed on demand.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use microprotocol_util::clock::LocalTime;

pub const KIND_SESSION: &str = "session";
pub const KIND_USER: &str = "user";
pub const KIND_ASSISTANT: &str = "assistant";
pub const KIND_TOOL_CALL: &str = "tool_call";
pub const KIND_TOOL_RESULT: &str = "tool_result";
pub const KIND_APPROVAL: &str = "approval";
pub const KIND_SHELL: &str = "shell";
pub const KIND_NOTICE: &str = "notice";
pub const KIND_RETRACT: &str = "retract";
pub const KIND_COMPACTION: &str = "compaction";
/// the emergency provider's entries (docs/emergency-provider.md, "In the record"); snake_case, as
/// the record's other kinds are. `emergency` is not in context, so an older reader skips it; the
/// other two are in context, so a segment that carries one is `segment::VERSION_EMERGENCY` (2)
pub const KIND_EMERGENCY: &str = "emergency";
pub const KIND_EMERGENCY_COMPACTION: &str = "emergency_compaction";
pub const KIND_EMERGENCY_CLEAR: &str = "emergency_clear";

/// one entry, as on disk: `kind`, `seq`, `at`, `kept`, then its own fields
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Entry(pub Map<String, Value>);

fn is_false(b: &bool) -> bool {
    !*b
}

/// one tool's output as the human saw it, repeated to the model in the turn's
/// context (the `direct_output` of a `user` entry and of a `submit`;
/// docs/tool-output.md, "Direct output")
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirectOutput {
    /// the tool call's id
    pub call: String,
    /// the tool's name
    pub tool: String,
    /// the block id, made by the harness: the first 8 hex digits of a hash of the call id and the
    /// entry's seq, so a replay renders the same bytes; text cannot guess it to forge its close tag
    pub id: String,
    /// the output, as the human saw it
    pub text: String,
}

/// one macromail message the harness's nudge carried into the turn, shown to the model as data
/// (the `mail` of a `user` entry and of a `submit`; `context::mail_blocks`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mail {
    /// the message's id (`fx-macromail` names it so)
    pub id: String,
    /// the message as `fx-macromail read` prints it: its front matter (`from-agent`, `created`) and its body
    pub text: String,
}

/// one instruction file, as the turn's context carries it (since v8.22.0; the `instructions` of a
/// `user` entry and of a `submit`; `context::instructions_blocks`): data for the model, newest copy of its `id` wins
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instructions {
    /// the file's name for the record: a later copy with the same id replaces the earlier
    pub id: String,
    /// the level it comes from: `user`, `macrospace` or `microspace`
    pub level: String,
    /// where it lives, in the `$(...)/` notation
    pub path: String,
    /// the file's text; for a diff block (`diff`), the unified diff of it
    pub text: String,
    /// (since the release after v8.26.0) `text` is a diff against the key's latest copy, not the whole file:
    /// `instructions_diff::make_diff`; left out when false
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diff: bool,
    /// with `diff`: the hash (`instructions_diff::text_hash`) of the text the diff applies to
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// with `diff`: the hash of the text the diff gives
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// (since the release after v8.38.0) the names of the sections that changed (`instructions_diff::changed_sections`):
    /// a hint beside a diff block or a whole re-send of a changed file, never hashed; left out when empty
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// (since the release after v8.46.0) this piece ends a group: `user_content_full` puts each group in a `<turn-context>`
    /// block of its own, ahead of the text, so a cache point can follow it; left out when false, and an older reader
    /// skips it (docs/turn-context.md, "Cache groups")
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cache_point: bool,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// an entry's kind-specific fields, typed. Optional fields are omitted when
/// empty or false; `Unknown` stands for a kind this build does not know, or a
/// known kind whose fields do not parse
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Body {
    Session {
        mica: String,
        core: String,
        /// the binding's label (see `provider-changed`'s `name`): a
        /// shorthand's name or `<provider>/<model name>`; shown, never parsed
        provider: String,
    },
    /// the human's line. A line the harness sent on its own (the mail
    /// nudge) also carries `origin`, which `Entry::origin` reads and
    /// `Entry::with_origin` sets: it is not a field here, so a build that
    /// names this variant's fields is not broken by it (docs/line-origin.md).
    /// The harness's environment lines ride the same way, as `context`
    /// (`Entry::context`, `Entry::with_context`, docs/turn-context.md)
    User {
        text: String,
    },
    Assistant {
        text: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        calls: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        native: Option<Map<String, Value>>,
    },
    ToolCall {
        call_id: String,
        tool: String,
        #[serde(default)]
        arguments: Map<String, Value>,
    },
    ToolResult {
        call_id: String,
        tool: String,
        ok: bool,
        content: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attachments: Vec<String>,
        /// (since v8.1.0) text the human reads as a card under the call, as on the `tool-result`
        /// event; never cut on replay (docs/tool-output.md, "The events")
        #[serde(default, skip_serializing_if = "Option::is_none")]
        show: Option<crate::ui_events::Show>,
        /// (since the next release) the call ran with `direct`: the human saw its output, and
        /// the next turn repeats it (docs/tool-output.md, "Direct output"); omitted when false
        #[serde(default, skip_serializing_if = "is_false")]
        direct: bool,
    },
    Approval {
        call_id: String,
        subject: String,
        answer: String,
        approved: bool,
    },
    Shell {
        command: String,
        output: String,
        code: i64,
        #[serde(default, skip_serializing_if = "is_false")]
        shared: bool,
    },
    Notice {
        text: String,
        voice: String,
        /// a network report's structure, as on the `notice` event (omitted
        /// otherwise; docs/network-reports.md)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net: Option<crate::ui_events::NetReport>,
    },
    Retract {
        of: u64,
        reason: String,
    },
    Compaction {
        summary: String,
        core: String,
        /// how many entries follow as copies --- an integer, unlike the common `kept`
        kept: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pre_tokens: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        post_tokens: Option<i64>,
        /// (since the next release) what the compaction request cost, as the core's `compacted` reported it
        #[serde(default, skip_serializing_if = "Option::is_none")]
        usage: Option<crate::core_wire::CompactionUsage>,
    },
    /// (since the emergency provider) the agent switched to the emergency provider (`on`) or back
    /// (`off`): what follows is in the emergency context, or in the main one again. Replayed as a
    /// `history` line; not in either context itself (docs/emergency-provider.md)
    Emergency {
        state: crate::emergency_provider::Mark,
        /// the emergency provider's name (`fireworks`)
        provider: String,
        /// who switched it: an agent's address, or the human's marker ([`STARTER_FELIX`](crate::agents::STARTER_FELIX))
        by: String,
    },
    /// (since the emergency provider) a compaction of the emergency context alone: the main
    /// context is left as it was. Its fields are the `compaction` entry's, less `kept`
    EmergencyCompaction {
        summary: String,
        core: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pre_tokens: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        post_tokens: Option<i64>,
    },
    /// (since the emergency provider) the emergency context was cleared (`/clear` on the emergency
    /// provider); the main context is left as it was. Drops `cache.json`, as does a compaction
    EmergencyClear {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        reason: String,
    },
    #[serde(other)]
    Unknown,
}

impl Entry {
    /// a new entry of `body`, at `at` (local RFC 3339 to the second), no `seq` yet
    pub fn new(body: &Body, at: &str) -> Self {
        let Value::Object(fields) = serde_json::to_value(body).unwrap_or_default() else { return Self::default() };
        let mut map = Map::new();
        map.insert("kind".into(), fields.get("kind").cloned().unwrap_or(Value::Null));
        map.insert("at".into(), Value::String(at.into()));
        map.extend(fields.into_iter().filter(|(k, _)| k != "kind"));
        Self(map)
    }

    /// `new`, at the current local time
    pub fn now(body: &Body) -> Self {
        Self::new(body, &LocalTime::now().iso_seconds())
    }

    /// one segment line's object; an error for anything but a JSON object
    pub fn parse(line: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str::<Map<String, Value>>(line).map(Self)
    }

    pub fn kind(&self) -> &str {
        self.0.get("kind").and_then(Value::as_str).unwrap_or("")
    }

    pub fn seq(&self) -> Option<u64> {
        self.0.get("seq").and_then(Value::as_u64)
    }

    pub fn at(&self) -> &str {
        self.0.get("at").and_then(Value::as_str).unwrap_or("")
    }

    /// a compaction's copy; a `compaction` entry's integer `kept` reads false
    pub fn kept(&self) -> bool {
        self.0.get("kept").and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.get(key)
    }

    /// where a `user` entry's line came from (`ui_events::ORIGIN_MAIL`):
    /// None when the human typed it
    pub fn origin(&self) -> Option<&str> {
        self.0.get("origin").and_then(Value::as_str)
    }

    /// this entry marked as a line the harness sent itself, from `origin`
    /// (an empty `origin` leaves it as it is)
    pub fn with_origin(mut self, origin: &str) -> Self {
        if !origin.is_empty() {
            self.0.insert("origin".into(), Value::String(origin.into()));
        }
        self
    }

    /// the tool outputs a `user` entry repeats to the model, as `user_content_with` renders
    /// them: empty for an entry with none. They ride beside the typed fields, as `context` does
    pub fn direct_output(&self) -> Vec<DirectOutput> {
        self.0.get("direct_output").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    /// this entry carrying `direct_output`; an empty list leaves it as it is
    pub fn with_direct_output(mut self, copies: &[DirectOutput]) -> Self {
        if !copies.is_empty() {
            self.0.insert("direct_output".into(), serde_json::to_value(copies).unwrap_or_default());
        }
        self
    }

    /// (since v8.21.0) the mail a `user` entry carries to the model, as `user_content_with_mail`
    /// renders it: empty for an entry with none. It rides beside the typed fields, as `direct_output` does
    pub fn mail(&self) -> Vec<Mail> {
        self.0.get("mail").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    /// this entry carrying `mail`; an empty list leaves it as it is
    pub fn with_mail(mut self, mail: &[Mail]) -> Self {
        if !mail.is_empty() {
            self.0.insert("mail".into(), serde_json::to_value(mail).unwrap_or_default());
        }
        self
    }

    /// (since v8.22.0) the instruction files a `user` entry carries to the model, as
    /// `user_content_full` renders them: empty for an entry with none. They ride beside the typed fields, as `mail` does
    pub fn instructions(&self) -> Vec<Instructions> {
        self.0.get("instructions").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }

    /// this entry carrying `instructions`; an empty list leaves it as it is
    pub fn with_instructions(mut self, files: &[Instructions]) -> Self {
        if !files.is_empty() {
            self.0.insert("instructions".into(), serde_json::to_value(files).unwrap_or_default());
        }
        self
    }

    /// where a `tool_call` entry's call ran, as the audit's `sandboxed`:
    /// `Some(false)` on the host, `Some(true)` in the sandbox, None when the
    /// entry doesn't say (an older record, or a core's own entry). It rides
    /// beside the typed fields, as `origin` does (docs/segment-format.md)
    pub fn sandboxed(&self) -> Option<bool> {
        self.0.get("sandboxed").and_then(Value::as_bool)
    }

    /// this entry carrying `sandboxed`
    pub fn with_sandboxed(mut self, sandboxed: bool) -> Self {
        self.0.insert("sandboxed".into(), Value::Bool(sandboxed));
        self
    }

    /// the harness's own lines for a `user` entry (session, file/editor,
    /// now, cwd), joined by newlines, without any tag: None when it has
    /// none (an empty one counts as none)
    pub fn context(&self) -> Option<&str> {
        self.0.get("context").and_then(Value::as_str).filter(|c| !c.is_empty())
    }

    /// this entry carrying `context` (an empty one leaves it as it is)
    pub fn with_context(mut self, context: &str) -> Self {
        if !context.is_empty() {
            self.0.insert("context".into(), Value::String(context.into()));
        }
        self
    }

    pub fn str_field(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    /// the typed view
    pub fn body(&self) -> Body {
        serde_json::from_value(Value::Object(self.0.clone())).unwrap_or(Body::Unknown)
    }

    /// this entry with `seq` set, in the canonical key order
    pub fn with_seq(&self, seq: u64) -> Self {
        self.rebuilt(Some(seq), self.kept())
    }

    /// a compaction's copy: `kept: true`, no `seq` (the writer assigns it),
    /// otherwise the same object
    pub fn as_kept(&self) -> Self {
        self.rebuilt(None, true)
    }

    /// `kind`, `seq`, `at`, `kept` (when true), then the rest in their order; a
    /// non-bool `kept` (the compaction's count) stays with the rest
    fn rebuilt(&self, seq: Option<u64>, kept: bool) -> Self {
        let mut map = Map::new();
        if let Some(kind) = self.0.get("kind") {
            map.insert("kind".into(), kind.clone());
        }
        if let Some(seq) = seq {
            map.insert("seq".into(), seq.into());
        }
        if let Some(at) = self.0.get("at") {
            map.insert("at".into(), at.clone());
        }
        if kept {
            map.insert("kept".into(), true.into());
        }
        let common = |k: &str, v: &Value| matches!(k, "kind" | "seq" | "at") || (k == "kept" && v.is_boolean());
        map.extend(self.0.iter().filter(|(k, v)| !common(k, v)).map(|(k, v)| (k.clone(), v.clone())));
        Self(map)
    }

    /// the entry as one segment line, without the `\n`
    pub fn to_line(&self) -> String {
        serde_json::to_string(&self.0).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_entry_carries_its_origin_beside_the_typed_fields() {
        let typed = Entry::new(&Body::User { text: "hi".into() }, "2026-11-16T09:00:00+11:00");
        assert_eq!(typed.origin(), None);
        assert_eq!(typed.clone().with_origin(""), typed);
        let nudge = typed.with_origin("mail").with_seq(3);
        assert_eq!(nudge.origin(), Some("mail"));
        assert_eq!(nudge.to_line(),
                   r#"{"kind":"user","seq":3,"at":"2026-11-16T09:00:00+11:00","text":"hi","origin":"mail"}"#);
        assert_eq!(nudge.body(), Body::User { text: "hi".into() });
        assert_eq!(Entry::parse(&nudge.to_line()).unwrap().as_kept().origin(), Some("mail"));
    }

    #[test]
    fn a_tool_call_entry_carries_where_it_ran_beside_the_typed_fields() {
        let call = Body::ToolCall { call_id: "c".into(), tool: "run-shell".into(), arguments: Map::new() };
        let plain = Entry::new(&call, "2026-12-01T09:00:00+11:00");
        assert_eq!(plain.sandboxed(), None, "an older record has none");
        for ran in [false, true] {
            let with = plain.clone().with_sandboxed(ran).with_seq(4);
            assert_eq!(with.sandboxed(), Some(ran));
            assert_eq!(with.body(), call, "the typed fields are as they were");
            assert_eq!(Entry::parse(&with.to_line()).unwrap().as_kept().sandboxed(), Some(ran));
        }
        assert_eq!(plain.clone().with_sandboxed(false).to_line(),
                   r#"{"kind":"tool_call","at":"2026-12-01T09:00:00+11:00","call_id":"c","tool":"run-shell","arguments":{},"sandboxed":false}"#);
        // a flag that is not a bool reads as none
        assert_eq!(Entry::parse(r#"{"kind":"tool_call","at":"a","call_id":"c","tool":"t","sandboxed":"no"}"#).unwrap().sandboxed(), None);
    }

    #[test]
    fn a_user_entry_carries_its_context_beside_the_typed_fields() {
        let typed = Entry::new(&Body::User { text: "hi".into() }, "2026-11-16T09:00:00+11:00");
        assert_eq!(typed.context(), None);
        assert_eq!(typed.clone().with_context(""), typed);
        let with = typed.with_context("[now: 1]\n[cwd: $/]").with_origin("mail").with_seq(3);
        assert_eq!(with.context(), Some("[now: 1]\n[cwd: $/]"));
        assert_eq!(with.origin(), Some("mail"));
        assert_eq!(with.to_line(),
                   r#"{"kind":"user","seq":3,"at":"2026-11-16T09:00:00+11:00","text":"hi","context":"[now: 1]\n[cwd: $/]","origin":"mail"}"#);
        assert_eq!(with.body(), Body::User { text: "hi".into() });
        assert_eq!(Entry::parse(&with.to_line()).unwrap().as_kept().context(), Some("[now: 1]\n[cwd: $/]"));
        // an empty context in a file reads as none
        assert_eq!(Entry::parse(r#"{"kind":"user","at":"a","text":"x","context":""}"#).unwrap().context(), None);
    }

    #[test]
    fn new_orders_kind_and_at_first() {
        let e = Entry::new(&Body::User { text: "hi".into() }, "2026-10-30T15:12:04+11:00");
        assert_eq!(e.to_line(), r#"{"kind":"user","at":"2026-10-30T15:12:04+11:00","text":"hi"}"#);
        let e = e.with_seq(2);
        assert_eq!(e.to_line(), r#"{"kind":"user","seq":2,"at":"2026-10-30T15:12:04+11:00","text":"hi"}"#);
        assert_eq!((e.kind(), e.seq(), e.at(), e.kept()), ("user", Some(2), "2026-10-30T15:12:04+11:00", false));
        assert_eq!(e.body(), Body::User { text: "hi".into() });
        assert!(Entry::now(&Body::User { text: "x".into() }).at().len() >= 25);
    }

    #[test]
    fn optional_fields_are_omitted() {
        let e = Entry::new(&Body::Assistant { text: String::new(), calls: 0, native: None }, "t");
        assert_eq!(e.to_line(), r#"{"kind":"assistant","at":"t","text":""}"#);
        let e = Entry::new(&Body::Shell { command: "ls".into(), output: String::new(), code: 0, shared: false }, "t");
        assert_eq!(e.to_line(), r#"{"kind":"shell","at":"t","command":"ls","output":"","code":0}"#);
        let e = Entry::new(&Body::ToolResult { call_id: "c".into(), tool: "t".into(), ok: true, content: "/x".into(),
                                               attachments: vec![], show: None, direct: false }, "t");
        assert_eq!(e.to_line(), r#"{"kind":"tool_result","at":"t","call_id":"c","tool":"t","ok":true,"content":"/x"}"#);
    }

    #[test]
    fn a_tool_result_carries_show_and_an_older_one_reads_without_it() {
        use crate::ui_events::{Show, ShowFormat};
        let show = Show { format: ShowFormat::Markdown, text: "# t\n".into(), base: Some("$/docs/".into()) };
        let e = Entry::new(&Body::ToolResult { call_id: "c".into(), tool: "output-show".into(), ok: true, content: "x".into(),
                                               attachments: vec![], show: Some(show.clone()), direct: false }, "t");
        assert_eq!(e.to_line(), r##"{"kind":"tool_result","at":"t","call_id":"c","tool":"output-show","ok":true,"content":"x","show":{"format":"markdown","text":"# t\n","base":"$/docs/"}}"##);
        assert!(matches!(e.body(), Body::ToolResult { show: Some(s), .. } if s == show));
        let old = Entry::parse(r#"{"kind":"tool_result","at":"t","call_id":"c","tool":"t","ok":true,"content":"x"}"#).unwrap();
        assert!(matches!(old.body(), Body::ToolResult { show: None, .. }));
    }

    #[test]
    fn a_tool_result_carries_direct_and_an_older_one_reads_without_it() {
        let e = Entry::new(&Body::ToolResult { call_id: "c".into(), tool: "run-shell".into(), ok: true, content: "x".into(),
                                               attachments: vec![], show: None, direct: true }, "t");
        assert_eq!(e.to_line(), r#"{"kind":"tool_result","at":"t","call_id":"c","tool":"run-shell","ok":true,"content":"x","direct":true}"#);
        assert!(matches!(e.body(), Body::ToolResult { direct: true, .. }));
        let old = Entry::parse(r#"{"kind":"tool_result","at":"t","call_id":"c","tool":"t","ok":true,"content":"x"}"#).unwrap();
        assert!(matches!(old.body(), Body::ToolResult { direct: false, .. }));
    }

    #[test]
    fn a_user_entry_carries_mail_beside_its_text_and_leaves_it_out_when_none() {
        let m = Mail { id: "20261206145547-mitp-mitp".into(), text: "---\nfrom-agent: a\n---\nhi".into() };
        let e = Entry::new(&Body::User { text: "check".into() }, "t");
        assert!(e.mail().is_empty());
        assert_eq!(e.clone().with_mail(&[]).to_line(), e.to_line());
        let e = e.with_mail(std::slice::from_ref(&m));
        assert_eq!(Entry::parse(&e.to_line()).unwrap().mail(), vec![m]);
        assert!(e.to_line().contains(r#""mail":[{"id":"20261206145547-mitp-mitp","text":"---\nfrom-agent: a\n---\nhi"}]"#));
    }

    #[test]
    fn a_user_entry_carries_instruction_files_beside_its_text_and_leaves_them_out_when_none() {
        let f = Instructions { id: "user-memory".into(), level: "user".into(), path: "$(user-config)/MEMORY.md".into(), text: "- a".into(), ..Default::default() };
        let e = Entry::new(&Body::User { text: "check".into() }, "t");
        assert!(e.instructions().is_empty());
        assert_eq!(e.clone().with_instructions(&[]).to_line(), e.to_line());
        let e = e.with_instructions(std::slice::from_ref(&f));
        assert_eq!(Entry::parse(&e.to_line()).unwrap().instructions(), vec![f]);
        assert!(e.to_line().contains(r#""instructions":[{"id":"user-memory","level":"user","path":"$(user-config)/MEMORY.md","text":"- a"}]"#));
    }

    #[test]
    fn a_cache_point_survives_the_record_and_is_left_out_when_false() {
        let marked = Instructions { id: "x".into(), level: "user".into(), path: "p".into(), text: "t".into(), cache_point: true, ..Default::default() };
        let line = Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(std::slice::from_ref(&marked)).to_line();
        assert!(line.contains(r#""cache_point":true"#), "{line}");
        assert_eq!(Entry::parse(&line).unwrap().instructions(), vec![marked.clone()]);
        let plain = Instructions { cache_point: false, ..marked };
        let line = Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(&[plain]).to_line();
        assert!(!line.contains("cache_point"), "{line}");
        // an old record has none, and reads as false
        let old = Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(&[Instructions { id: "x".into(), ..Default::default() }]);
        assert!(!Entry::parse(&old.to_line()).unwrap().instructions()[0].cache_point);
    }

    #[test]
    fn a_diff_file_keeps_its_hashes_and_an_older_reader_sees_a_plain_file() {
        let f = Instructions { id: "user-memory".into(), level: "user".into(), path: "p".into(), text: "@@ -1,1 +1,1 @@\n-a\n+b\n".into(), diff: true, from: Some("h1".into()), to: Some("h2".into()), ..Default::default() };
        let e = Entry::new(&Body::User { text: "check".into() }, "t").with_instructions(std::slice::from_ref(&f));
        assert_eq!(Entry::parse(&e.to_line()).unwrap().instructions(), vec![f]);
        assert!(e.to_line().contains(r#""diff":true,"from":"h1","to":"h2""#), "{}", e.to_line());
        // a whole file's line has none of the three
        let whole = Instructions { id: "x".into(), level: "user".into(), path: "p".into(), text: "t".into(), ..Default::default() };
        let line = Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(&[whole]).to_line();
        assert!(!line.contains("diff") && !line.contains("\"from\""), "{line}");
    }

    #[test]
    fn the_changed_names_round_trip_and_an_older_line_still_parses() {
        let f = Instructions { id: "x".into(), level: "user".into(), path: "p".into(), text: "t".into(), changed: vec!["Tiers".into(), "Shutdown".into()], ..Default::default() };
        let line = Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(std::slice::from_ref(&f)).to_line();
        assert!(line.contains(r#""changed":["Tiers","Shutdown"]"#), "{line}");
        assert_eq!(Entry::parse(&line).unwrap().instructions(), vec![f]);
        // a line without it parses, with none; an empty list stays off the wire
        let old = r#"{"kind":"user","at":"t","text":"c","instructions":[{"id":"x","level":"user","path":"p","text":"t"}]}"#;
        assert!(Entry::parse(old).unwrap().instructions()[0].changed.is_empty());
        let none = Instructions { id: "x".into(), level: "user".into(), path: "p".into(), text: "t".into(), ..Default::default() };
        assert!(!Entry::new(&Body::User { text: "c".into() }, "t").with_instructions(&[none]).to_line().contains("changed"));
    }

    #[test]
    fn a_user_entry_carries_direct_output_beside_its_text() {
        let copy = DirectOutput { call: "toolu_1".into(), tool: "run-shell".into(), id: "k3f9q2c1".into(), text: "ok\n".into() };
        let e = Entry::new(&Body::User { text: "hi".into() }, "t");
        assert!(e.direct_output().is_empty());
        assert_eq!(e.clone().with_direct_output(&[]).to_line(), e.to_line());
        let e = e.with_direct_output(std::slice::from_ref(&copy));
        assert_eq!(e.to_line(), r#"{"kind":"user","at":"t","text":"hi","direct_output":[{"call":"toolu_1","tool":"run-shell","id":"k3f9q2c1","text":"ok\n"}]}"#);
        assert_eq!(Entry::parse(&e.to_line()).unwrap().direct_output(), vec![copy]);
    }

    #[test]
    fn kept_copies_keep_everything_else() {
        let line = r#"{"kind":"tool_call","seq":4,"at":"a","call_id":"c","tool":"run-shell","arguments":{"command":"ls"},"future":1}"#;
        let e = Entry::parse(line).unwrap();
        let copy = e.as_kept().with_seq(9);
        assert_eq!(copy.to_line(),
                   r#"{"kind":"tool_call","seq":9,"at":"a","kept":true,"call_id":"c","tool":"run-shell","arguments":{"command":"ls"},"future":1}"#);
        assert!(copy.kept());
        assert_eq!(copy.with_seq(10).to_line().matches("\"kept\":true").count(), 1);
    }

    #[test]
    fn a_compactions_kept_is_its_count() {
        let line = r#"{"kind":"compaction","seq":1,"at":"a","summary":"s","core":"micro","kept":6}"#;
        let e = Entry::parse(line).unwrap();
        assert!(!e.kept());
        assert_eq!(e.with_seq(1).to_line(), line);
        assert_eq!(e.body(), Body::Compaction { summary: "s".into(), core: "micro".into(), kept: 6, pre_tokens: None,
                                                post_tokens: None, usage: None });
    }

    #[test]
    fn unknown_and_malformed_kinds() {
        assert_eq!(Entry::parse(r#"{"kind":"future","seq":1}"#).unwrap().body(), Body::Unknown);
        assert_eq!(Entry::parse(r#"{"kind":"user","seq":1}"#).unwrap().body(), Body::Unknown);
        assert_eq!(Entry::parse(r#"{"seq":1}"#).unwrap().kind(), "");
        assert!(Entry::parse("[1]").is_err());
        let e = Entry::parse(r#"{"kind":"user","at":"a","text":"t"}"#).unwrap();
        assert_eq!((e.seq(), e.str_field("text"), e.str_field("nope")), (None, "t", ""));
        assert_eq!(e.get("text"), Some(&Value::String("t".into())));
    }
}
