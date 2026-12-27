# An agent's status

- **Since:** v7.13.0
- **The design:** fx-agents-arch's `docs/2026-12-01-agent-states-design.md`, which also has the looks
- **Covers:** the `status` field and its tokens (`agents::AgentStatus`)
- **Leaves to others:** how maha works the state out, and how an app draws it


## The idea

- **One state per agent,** worked out once by the harness: its Level 3 state
- **Sent as `status`,** a kebab-case token, on the session summary (`SummaryFields::status`), each `list-agents` entry (`AgentEntry::status`)
- **The `conversations` items** are maha's type (`ConversationInfo`), not mitp's: maha adds `status` there
- **The apps only draw it:** scopekit holds the table from token to name and look
- **Optional everywhere:** absent from an older harness, and an app then works the state out itself
- **A token a build doesn't know** reads as `Unknown` (`#[serde(other)]`), shown as "Unknown"
- **Not on the wire:** the output spin ("AI outputting", "Tool outputting") stays in the apps


## The tokens

| Token               | Name                |
| ------------------- | ------------------- |
| `exiting`           | Exiting             |
| `restarting`        | Restarting          |
| `starting`          | Starting            |
| `needs-approval`    | Needs approval      |
| `has-question`      | Has a question      |
| `stops-after-turn`  | Stopping after turn |
| `compacting`        | Compacting          |
| `waiting-on-worker` | Tool running        |
| `waiting-on-ai`     | Waiting on AI       |
| `active-elsewhere`  | Active elsewhere    |
| `failed`            | Failed              |
| `stopped-has-mail`  | Stopped (has mail)  |
| `stopped`           | Stopped             |
| `paused-till-reset` | Paused till reset   |
| `paused-for-credit` | Paused for credit   |
| `paused-by-pacer`   | Paused by pacer     |
| `asleep`            | Asleep              |
| `idle`              | Idle                |
| `exited`            | Exited              |
| `inactive`          | Inactive            |

- **`AgentStatus::name()`** gives the name, for words in a terminal
- **When each is sent** is the design's table, "The Level 3 states"
- **`waiting-on-worker` reads "Tool running"** (since v7.15.0): it is sent while any tool call runs, and most are not shells; the token stays, so there is no wire change
- **`compacting`** (since v7.15.0): a compaction runs, whether the idle one, the cold check's "Compact first" or one in a turn
  - **MICA's `title` line** gains an optional `step`, with the value `compacting` while a compaction runs
  - **maha copies `step` into the summary,** and its status rule gives `compacting`, after `stops-after-turn` and before `waiting-on-worker`
  - **Level 2:** Working; **look:** Waiting on AI's
  - **An older maha** never sends it, so a compaction shows as Waiting on AI or Idle; an older app shows the token as Unknown
- **A token added later** ships here and in scopekit first: until an app moves its pin, it shows Unknown


## The open call

- **`SummaryFields::open_call`** (since v8.43.0), optional, sent only beside the summary's `tool: true`
  - `tool`: the oldest open call's tool name, kebab-case (`release-gate`)
  - `call`: its call id, for the click that reveals its transcript row
  - `more`: how many other calls are open; absent when none
- **Example:** `"tool": true, "open_call": {"tool": "release-gate", "call": "c17", "more": 2}`
- **Words:** an app reads "Tool running: release-gate and 2 more"; with no field it reads "Tool running"
- **An older reader** ignores the field; **an older harness** sends none
- **Design:** arch's 004716


## Compatibility

- **Additive:** an older reader ignores `status`
- **A source break, not a wire break:** a Rust struct literal of `AgentEntry`, `Worker` or `ShellInfo` must add `status`, and one of `Event::ShellRun` must add `worker`
- **`SummaryFields`** has `Default`, so a literal with `..Default::default()` needs no change
