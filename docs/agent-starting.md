# Agents starting agents: the wire

An agent can start another agent in a microspace of the window's macrospace, give it a task, and list who is running. This spec is the wire for it, across its links: MICA and its macro harness, the harness protocol's agent `start` payload and session summary, a line's origin, and the report records, now audit entries. The design is fx-agents-arch's `docs/agent-starting-design.md`; this spec wins where they differ. Additive within JSONL protocol 2 (see "Versions").


## The parts

- **MICA** has two tools, `start-agent` and `list-agents`, offered only when the harness offers the feature; each writes a line to the harness and waits for the answer
- **The macro harness** (fx-macroharness) takes those lines out of the stream, starts the agent (a harness protocol `start` of kind `agent`, with the added fields below), and answers MICA
- **The new agent** is an ordinary agent with a `starter` and a `role`, whose first message is the task, as a `line` with origin `agent`
- **This repo** has the types: `agents` (the vocabulary and the field structs), the lines in `ui_events`, and (until v6.0.0) the report records in `microprotocol_util::reports`


## The feature

The harness names `start-agent` (`ui_events::HARNESS_FEATURE_START_AGENT`) in its `harness` line's `features` (docs/viewer-protocol.md, "The 'you're under a harness' line"):

```json
{"type":"harness","features":["viewer","editor","shells","start-agent"],"version":"0.23.0"}
```

- **Offered:** MICA offers the two tools, and sends the lines below
- **Not offered:** MICA offers neither tool; a harness that gets a `start-agent` it did not offer answers `start-refused` with `not-offered`


## MICA to the harness

Two `ui_events::Event` variants, each with a `req`: MICA's id for the call (the tool call's id), repeated by the answer. The harness takes them out of the stream, as it does MICA's `shell-*` lines.

```json
{"type":"start-agent","req":"toolu_01R","name":"review-carplay","provider":"anthropic","model":"sonnet","role":"review","task":"Review docs/carplay-design.md and mail me the findings."}
{"type":"start-agent","req":"toolu_01S","microspace":"mitp","name":"wire-check","provider":"anthropic","model":"opus","role":"other","task":"Check the wire fixtures."}
{"type":"list-agents","req":"toolu_01L"}
{"type":"list-agents","req":"toolu_01M","microspace":"mitp"}
```

- **`start-agent`**
  - `req`, `name`, `provider`, `model`, `role` and `task` are required (a line without one is not a `start-agent`)
  - `microspace`: a macromail code (`mitp`) or a path; left out for the caller's own microspace
  - `name`: the new conversation's name, and so the second half of its address (`CODE/NAME`)
  - `provider` and `model`: as `/provider` and `/model` take them; the harness passes them on to the new agent's launch, and MICA there refuses what it can't resolve
  - `role`: any name (`agents::Role`): `engineer`, `designer`, `leadarch`, or `other` for any other job
    - since v8.20.0 it is an open name, the folder `roles/<role>/` of each level; before it was `coding`, `design`, `review` or `other`
    - the lines are the same, and those four values are names now
    - an older build reads a name it doesn't know as `other`
    - `Role::is_folder_name` says whether a name can name a folder (letters, digits, `-` and `_`)
  - `tier` (since v6.8.0, optional): the tier the new agent pins (`large`, `small`, `tiny`, or a user's own: docs/model-tiers.md). MICA sends it beside the `provider` and `model` it resolves now; a harness that knows it passes `--tier` and drops the pair, an older one ignores it and pins the pair
  - `home` (since v6.8.0, optional): the new agent's home, a directory of the target microspace in the form of `cwd` (docs/agent-home.md); left out for the default
  - `task`: the first message
- **`list-agents`:** `req`, and `microspace` as above


## The harness to MICA

Three `ui_events::Request` variants, read on MICA's input after a `harness` line has named `start-agent`, as `shell-result` is after one that names `shells`. They are matched to the call by `req`; the input side needs nothing more.

```json
{"type":"agent-started","req":"toolu_01R","address":"arch/review-carplay","session":"s12"}
{"type":"start-refused","req":"toolu_01S","reason":"bad-model","detail":"no model 'opus9' for provider anthropic: sonnet, opus, haiku"}
{"type":"start-refused","req":"toolu_01T","reason":"microspace-full","active":[{"name":"arch","address":"arch/arch","starter":"felix","role":"design","state":"working"}]}
{"type":"agents","req":"toolu_01L","agents":[{"name":"arch","address":"arch/arch","starter":"felix","role":"design","provider":"anthropic/opus","state":"idle","started":"2026-11-19 14:30:00+11:00"}]}
```

- **`agent-started`:** `req`, `address` (`CODE/NAME`, what macromail takes), and `session`, the harness's id for the new session (omitted when empty), and
  - `warning` (since v8.20.0): a line for the model about the start, such as a role that was no folder name and started as `other` (omitted when empty; an older reader ignores it)
- **`start-refused`:** `req`, `reason`, and
  - `detail`: a line for the model; MICA's own text for `bad-provider` and `bad-model`, so the model sees which names exist (omitted when empty)
  - `active`: the microspace's active agents (`agents::AgentEntry`), so the work can go to one of them by macromail; sent with `microspace-full`, and omitted when empty
- **`agents`:** `req`, and `agents`, the microspace's agents: the active ones, then the agents with no session in this harness, told apart by `state` `unknown` and an off `status`; absent reads as none
- **Every `req` gets one answer:** a harness that offered the feature answers each `start-agent` with `agent-started` or `start-refused`, and each `list-agents` with `agents`; what MICA does with no answer is its own business, not the wire's


### Refusal reasons

`agents::StartRefusal`, in `reason`; a reason this build doesn't know reads as `other`:

| reason               | when                                                                     |
| -------------------- | ------------------------------------------------------------------------ |
| `microspace-full`    | the microspace has its cap of active agents; `active` lists them         |
| `name-taken`         | an agent has that name, or one whose slug is the same                    |
| `bad-provider`       | the provider didn't resolve; `detail` has MICA's text                    |
| `bad-model`          | the model didn't resolve; `detail` has MICA's text                       |
| `unknown-microspace` | the microspace is not in the window's macrospace, or the code names none |
| `not-offered`        | this harness doesn't offer the start, or not to this kind of session     |
| `bad-config`         | the config didn't load (a clash, a bad file); `detail` has MICA's text   |
| `red-alert`          | a Red Alert is on, so no agent starts (since 093432)                     |

- **`bad-config`** is new (since v8.19.0); an older reader decodes it as `other` and still shows `detail`


#### Exit codes

- **When MICA fails to start,** it exits with the code of the reason, so the reader needs no words from stderr
- **One source for both sides:** `StartRefusal::exit_code()` and `StartRefusal::from_exit_code(i32)`, each returning `None` when there is no match
- **Codes:**
  - 78 `bad-config` (`EX_CONFIG` of `sysexits.h`)
  - 79 `bad-provider`
  - 80 `bad-model`
  - 81 `name-taken`
- **MICA's own 1 and 2** are left alone; any other code is no reason, and the reader falls back to the words


### An entry

`agents::AgentEntry`, in `agents` and `active`:

- `name`, `address`: required
- `starter`: an agent's address, or the human's marker (`agents::STARTER_FELIX`); absent reads as empty
- `role`: as above; absent reads as `other`
- `provider`: as the session summary's `provider` has it; omitted when empty
- `state`: `working`, `idle`, `waiting` (at a question for the human), `approval` (at an approval gate), `paused` (shown as asleep since v6.12.0: the wire's token stays) or `unknown` (`agents::AgentState`); absent, and a state this build doesn't know, read as `unknown`
- `started`: when it started, `2026-11-19 14:30:00+11:00`; omitted when not known
- `file`: set for an active file agent (the MICA behind an open editor or viewer, docs/file-sessions.md): the file's path, relative to its microspace; omitted for a folder agent, so a folder agent's entry is as it was. Only a file agent has it, so it marks one. Its `address` is `CODE/NAME`, with NAME the file conversation's slug (or short id), as for any conversation, so a lister can mail it
- `status` (since v7.13.0): the agent's Level 3 state token (`agents::AgentStatus`, [agent-status.md](agent-status.md)); omitted by an older harness.
  - **No session:** `agents` lists such an agent too, with `state` `unknown` and an off token as `status`: `inactive`, `exited`, `stopped`, `stopped-has-mail`, `failed` or `active-elsewhere`
  - **Order:** those entries come after the active ones, newest stamp first
  - **Reading:** a reader that wants only running agents must skip every off token, not just `inactive`
  - **No wire change:** the tokens were already there; `start-refused`'s `active` list stays active agents only
- `limit` (since v6.23.0): with the `limited` state, what stopped the agent and when it lifts, as `limits::LimitSummary` (the summary's `limit`): `kind` (`window`, `credit`, `cap`, or `other`), `resets_at` (epoch seconds, when known), `account` (when known), and `topup` and `emergency` when true; omitted when the agent is not limited, so an older entry is as it was and an older reader ignores it

```json
{"name":"notes","address":"mitp/notes","starter":"","role":"other","state":"idle","file":"docs/notes.md"}
```


### File agents

- **They may start agents:** a file agent's MICA offers `start-agent` and `list-agents` as a folder agent's does, when its harness offers the feature; before, a harness refused a start from a file session with `not-offered`
- **They are listed:** `agents` lists each active file agent of the microspace, marked by `file`
- **Only awake ones are listed:** `agents` lists a file agent only while it holds its conversation's lock (it is awake); an asleep file agent and an orphan are not listed. An asleep file agent can still be mailed by its address (docs/file-sessions.md, "Mail to a file agent")
- **Their starter:** when a file agent starts an agent, the harness records the starter from the sending session, which is the file conversation's own code and stamp (shown as `CODE/NAME`), never the folder agent's or the microspace's
- **They are not counted:** a file agent does not count towards the microspace's cap of active agents, so `microspace-full` is decided by folder agents alone, and its `active` list has no file agent


## The harness protocol's agent `start` and session summary

These are typed in fx-macroharness's `docs/protocol.md`; this repo documents the additions and gives the field structs (`agents::StartFields`, `agents::SummaryFields`).

- **The agent `start` payload** gains, all optional and left out when absent: `provider`, `model`, `name`, `starter` (an agent's address; absent for the human's own start), `role` and `task`. The harness applies them as launch flags (`--name`, the pin, `--starter`, `--role`) and sends `task` as the new agent's first `line`, with origin `agent`
- **The session summary** gains `starter` and `role`, optional and left out when absent. They are kept by code and stamp in the conversation's `meta.json`, so a rename of the starter shows as its new name
- **The session summary** also gains `starred` since 6.5.0: sent only when true, never `false` (docs/star-agents.md)
- **Since 6.8.0** the `start` payload also gains `tier` and `home`, and the summary `tier` (the resolved tier, omitted when the agent pins none) and `home` (always sent, the default too): docs/model-tiers.md and docs/agent-home.md. The `agents` entry gains `tier` beside `provider`
- **Since 8.9.0** the `start` payload also gains `file` and `view`, to start an agent on a file: [agent-packages.md](agent-packages.md) "Starting on a file"


## The line origin `agent`

The first message a starter gives an agent it started is a `line` with `origin` `agent` (`ui_events::ORIGIN_AGENT`; docs/line-origin.md). It is never `mail` and never absent, which reads as the human's. A front end shows it as from the starter.


## The report records, now in the audit log

Until v6.0.0 two more kinds of line, and from 5.9.0 a third (`resumed`), were kept in `$(user-state)/reports/runs.jsonl` as `microprotocol_util::reports::AgentRecord`, with a trim, read marks and a place in the `reports` session. All of that is removed (docs/reported-scripts.md); the audit log (docs/audit-log.md) holds what they said:

- **`agent-started`** is an `agent` entry with `event` `started`, and `by` (the starting agent), `role` and `model`; the entry's own keys give the new agent, its microspace and its time
- **`agent-first-message`** is a `mail` entry with `first_from_other` true: the first macromail from another agent, which maha flags when the mover delivers it
- **`resumed`** is a `harness` entry with `event` `resume-queue` (docs/resume-queue.md)
- **A reader of the old file** needs no help from this crate: the files are only plain JSON lines, and nothing writes them any more


## Versions

| what                                                                                                                                                                                                       | since                  |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------- |
| `start-agent`, `list-agents`, `agent-started`, `start-refused`, `agents`, the feature, the `agent` origin                                                                                                  | fx-microprotocol 5.3.0 |
| `agents` module: `Role`, `AgentState`, `StartRefusal`, `AgentEntry`, `StartFields`, `SummaryFields`                                                                                                        | fx-microprotocol 5.3.0 |
| `agent_records` in the `reports` event, `snapshot_all`, `Event::with_agent_records`                                                                                                                        | fx-microprotocol 5.3.0 |
| `reports::AgentRecord`, `append_agent`, `read_agent_records`, `first_line`, `ReadMarks::prune_ids`                                                                                                         | fx-microprotocol 5.3.0 |
| `AgentEntry::file`; file agents start agents, are listed and not counted                                                                                                                                   | fx-microprotocol 5.6.0 |
| `AgentRecord::Resumed`, `reports::ResumeEntry`                                                                                                                                                             | 5.9.0                  |
| the report records (`agent_records`, `AgentRecord`, `append_agent`, `read_agent_records`, `first_line`, `snapshot_all`, `ReadMarks::prune_ids`, `ResumeEntry`) removed; the audit log holds what they said | fx-microprotocol 6.0.0 |
