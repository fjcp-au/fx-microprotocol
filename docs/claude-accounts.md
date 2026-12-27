# Claude accounts

How the suite knows more than one Claude Code account: the record `claude-accounts.json`, the module `microprotocol_util::claude_accounts` that reads it, and the optional `account` of `usage-limits` and `usage-spend`. Since fx-microprotocol 6.12.0. The design is fx-agents-arch's `docs/2026-11-27-claude-accounts-design.md` (backlog item `20261122102001`).


## The idea

- **An account is a config directory:** `default` is `~/.claude`; another is `~/.claude-<name>/`, with `projects` linked to `~/.claude/projects`, so every conversation is found whichever account runs it
- **The suite records accounts, never a token:** the record names each account's directory and email, and which one is active
- **Written only by the account commands** (fx-microharness), atomically; read by fx-microclaude, MICA, fx-macroharness and, through `--claude-accounts --json`, FXMacroscope
- **No file means one account:** `default`, active, as the suite ran before


## The record

`$(user-state)/claude-accounts.json`:

```json
{"active":"work","accounts":{"default":{"dir":"/Users/me/.claude","email":"user@example.com"},"work":{"dir":"/Users/me/.claude-work","email":"user@work.example"}}}
```

- **`active`:** the name of the active account; a name that no account has is read as `default`
- **`accounts`:** by name, each with `dir` and, once known, `email` (from `claude auth status`; left out until then)
- **`switched_at`** (since v6.22.0): when the account command last set the active account, in epoch seconds (`Accounts::switched_at`), written at each switch, even to the same account; left out until the first switch, and read as `None` from a record older than v6.22.0. A program older than that keeps it in `extra`
- **No token, ever:** the agents can read `$(user-state)/` but never write it, and no type or fixture here holds a credential
- **A reader** (fx-microclaude, MICA, fx-macroharness) takes `read`: a missing, empty or damaged file reads as the default record, never as an error, as a damaged file must not stop an agent
- **A writer** (the account commands) takes `try_read_from`: `Ok(None)` for no file, `Err` for a damaged one, and it refuses on `Err`, so a damaged file is never overwritten with `default` and the new account alone
- **Unknown keys are kept** (`extra`, on the record and on each account), so a program older than a key does not lose it by rewriting the file
- **A name** is 1 to 32 of `a-z`, `0-9` and `-`, starting with a letter or digit (`is_valid_name`); a new account's name is not `default` (`is_valid_new_name`). The paths come from `dir_for` and `usage_file_for` (None for an invalid name), never built by a caller


## The module

`microprotocol_util::claude_accounts`, the one definition for every reader:

| Item                                                                                                                                                          | What it gives                                                                                                                                             |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `path()`                                                                                                                                                      | `$(user-state)/claude-accounts.json`                                                                                                                      |
| `read()`                                                                                                                                                      | the record (`Accounts`: `active`, `accounts` of `Account { dir, email }`, `switched_at`), the default record when there is no file                        |
| `active_dir()`                                                                                                                                                | the active account's config directory (`CLAUDE_CONFIG_DIR` for a core that runs it)                                                                       |
| `keychain_service(dir)`                                                                                                                                       | the keychain service holding that directory's credentials                                                                                                 |
| `credentials_file(dir)`                                                                                                                                       | the fallback `.credentials.json` in the directory, for when the keychain has no entry                                                                     |
| `try_read_from(file)`                                                                                                                                         | for a writer: `Ok(None)` when missing, `Err` when damaged                                                                                                 |
| `config_dir_env()`                                                                                                                                            | `CLAUDE_CONFIG_DIR` for a core: None for `default` (the variable is left unset), else the active directory                                                |
| `is_valid_name`, `is_valid_new_name`, `dir_for(home, name)`, `usage_file_for(state, name)`, `spend_file_for(state, name)`, `spend_lock_file_for(state, name)` | the one check of a name and the one place its paths are built                                                                                             |
| `shown(name)`, `DEFAULT_SHOWN`                                                                                                                                | (since v7.14.0) the name to show: `anthropic1` for `default` (`anthropic` before v8.10.0), any other name as itself; the stored name never changes |
| `stored(name)`, `is_reserved(name)`                                                                                                                           | (v8.10.0) `stored` maps `anthropic1`, `anthropic` and `default` to `default`, any other name to itself; `is_reserved` is true for those three only     |
| `read_from`, `*_in`                                                                                                                                           | the same with the file or the home directory given, for tests                                                                                             |

- **The keychain service** is `Claude Code-credentials` for `~/.claude`, else `Claude Code-credentials-` and the first 8 hex digits of the SHA-256 of the directory path. It is a name, not a secret. A caller passes the recorded `dir` verbatim, the string a core puts in `CLAUDE_CONFIG_DIR`: nothing is trimmed or canonicalized, so `/h/.claude-work/` and `/h/.claude-work` give different services, and only `home/.claude` exactly is the default


## On the wire

`usage-limits` (`ui_events::UsageLimits`) and `usage-spend` (`ui_events::UsageSpend`) gain an optional `account`: the account's name in the record.

```json
{"type":"usage-limits","source":"claude-subscription","observed_at":1794390000,"status":"allowed","account":"work"}
```

- **Absent means `default`,** so a sender that knows of no accounts stays as it was, and an older reader ignores the field
- **Files:** `usage-limits.json` holds the active account's figures, and the other accounts' figures go to `usage-limits-<name>.json`; the extra-usage spend of each account has its own file, `usage-spend.json` for `default` and `usage-spend-<name>.json` for any other name, with its lock beside it (`usage-spend.lock`, `usage-spend-<name>.lock`): `spend_file_for` and `spend_lock_file_for` (since v6.13.0), the one rule for the login that writes them and `fx-microharness --usage`, which reads the active account's
- **A reader showing figures** shows those of the account they are for, and the newest by `observed_at` among an account's reports (docs/usage-limits.md)
- **The fixtures** are in `docs/protocol-catalog.jsonl`; a test (`no_token_or_header_is_in_any_fixture`) scans them for credential words


## In the status line

The status that carries the provider, model and tier (`provider-changed`, and the session summary built from it) also carries the account, so an app shows it beside the provider (since v6.17.0).

```json
{"type":"provider-changed","name":"claude-code/opus","usage_limits":true,"tier":"large","account":"work"}
```

- **Where:** `ui_events::Event::ProviderChanged` gains an optional `account`, and so does `agents::SummaryFields`; the macro harness copies the one into the other, as it does `tier`
- **The name only:** the account's name in the record, never an email, a path or a token
- **The writer** sends only a name that passes `is_valid_name` (1 to 32 of `a-z0-9-`)
- **Provider names:** since v7.17.0 `provider-changed` also carries `display_name` and `model` ([provider-display-names.md](provider-display-names.md))
- **Readers treat it as untrusted:** they show it truncated and drop control characters; maha caps it as it caps `tier` (`SUMMARY_TEXT_MAX`)
- **The `default` account:** sent as `"default"` only when more than one account is recorded; otherwise the field is left out. miha, maha and the apps all follow this rule
- **Absent** when the agent is not on a named Claude account (another provider, or no account set), and from a MICA older than v6.17.0; it is left out, not sent as `null`
- **After a switch:** the new name is sent with the next `provider-changed`, at the next turn; a reader keeps showing the last one it had until then
- **A reader that doesn't know it** ignores it (the Swift decoders reject nothing they don't know)
- **Also on the limit:** `limits::Limit` carries the same optional `account`, the account the agent was on when a usage limit hit, on `turn_end.limit` and the `limit` event, since v6.18.0 ([limits.md](limits.md))
- **Fixtures:** the `provider-changed` line with `account` in `docs/protocol-catalog.jsonl`, and `tests/tiers_home_fixtures.rs`, which also decodes it as a v6.7.0 reader


## Compatibility (`docs/wire-policy.md`)

- **Additive:** two optional fields, a new module; nothing is dropped, renamed or newly required
- **A literal of `UsageLimits` or `UsageSpend` that lists its fields** needs `account: None` (or `..Default::default()` where the type has one)
- **Since v6.22.0:** `Accounts::switched_at`, `limits::LimitSummary::account` and `resume::Entry::account`, each optional and left out when absent; a struct literal of any of the three that lists its fields needs the new one (`None`)
- **Since v6.17.0:** `provider-changed` and the summary gain an optional `account`, additive; a literal of `Event::ProviderChanged` that lists its fields needs `account: None`, and one of `SummaryFields` needs `..Default::default()`
