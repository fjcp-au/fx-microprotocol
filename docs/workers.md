# Workers

- **A worker is a shell,** inside or outside the sandbox, and nothing else is (since v7.15.0; fx-agents-arch's `docs/2026-12-01-only-shells-are-workers-design.md`)
- **A command is its shell's state,** never a worker: the shell's row shows it running, and its output goes to the shell's history
- **A tool call waiting for approval is not a worker:** its agent's state is `needs-approval` (docs/agent-status.md)
  - No command exists until it is approved
- **MICA's own steps are agent states:** a compaction is `compacting`; a limit is `paused-till-reset` or `paused-for-credit`
- **The macro harness's chores are not workers:** each run writes a `harness` `chore` entry to the audit log (docs/audit-log.md, "The `harness` entries")


## A shell's worker id and status

- **`ShellInfo.worker`:** the shell's id as a worker, the same for the shell's life
- **`ShellInfo.status`:** a `WorkerStatus`, absent from a harness older than v7.13.0
- **The harness sends a shell only these:**

| Status     | When                                                                                                           |
| ---------- | -------------------------------------------------------------------------------------------------------------- |
| `starting` | the shell is not yet ready (its first prompt not seen)                                                         |
| `stopping` | a ^C went (`shell-interrupt`, or a client's Stop), its command has not ended                                   |
| `sleeping` | (since v8.15.0) a command printed the sleep mark and waits on purpose; the shell stays `busy`; Level 2 Resting |
| `running`  | a command runs or waits (`busy`)                                                                               |
| `idle`     | the shell is open, with no command running                                                                     |
| `done`     | the shell has ended, however it ended                                                                          |

- **The first match wins,** top to bottom; an ended shell is always `done`
- **A client's own states:** Output (`running` while output arrives, from the output ticks' `workers`), Asleep (an idle shell paused; not the same as `sleeping`, which a command asks for) and Unknown (a token it doesn't know)
- **`WorkerStatus` decodes any other token** as `unknown` (`#[serde(other)]`)


## Deprecated: no longer sent (since v7.15.0)

- **The types stay,** marked `#[deprecated]`, so that readers still decode an older harness
- **The next major release** removes them

| Item                                                                                                                | What it was                                                |
| ------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| `worker::Worker`, the `worker` event                                                                                | a worker's life, sent by MICA and the harness              |
| `harness-workers` (`ui_events::Event::HarnessWorkers`)                                                              | the harness's own workers, for the clients                 |
| the summary's `workers`                                                                                             | an agent's workers other than its shells                   |
| `worker-output`, `worker-stop`                                                                                      | a client's asks about a worker                             |
| the features `workers` and `worker-approval`                                                                        | the harness takes worker lines, and the approval hand-over |
| `shell-run`'s `worker`                                                                                              | the approved command's worker id                           |
| `shell-result`'s `worker` and `record`                                                                              | the command's worker id and record, for `worker-output`    |
| `WHAT_*` for the harness's own steps, `HARNESS_WHATS`, `MACROSPACE_WIDE_WHATS`, `harness_what`, `macrospace_wide`   | the harness's own workers                                  |
| the `WorkerStatus` tokens `needs-approval`, `queued`, `scheduled`, `failed-harness`, `failed`, `stopped`, `skipped` | states no shell reaches                                    |
| `$(user-state)/workers/` (the index) and the command records                                                        | the workers' record                                        |

- **A harness of v7.15.0 or later** ignores a `worker` line from an older MICA
- **A client of v7.15.0 or later** ignores `harness-workers` and the summary's `workers` from an older harness


## Scheduled prompts

- **Not workers:** since v7.18.0 they have their own frames, feature and audit entry (docs/scheduled-prompts.md)
- **The `worker-*` schedule frames** are deprecated and stay until the next major
- **Their page:** [scheduled-prompts.md](scheduled-prompts.md) holds the messages, the schedule rules, `schedules.json` and the features
