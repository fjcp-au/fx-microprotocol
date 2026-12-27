# The environment lists

Which of the parent's variables a sandboxed child inherits (since v7.7.0).
Covers the shared code in `microprotocol_sandbox::env_lists`.
The design is in fx-agents-arch (`2026-11-29-sandbox-environment-design.md`).
The toolbox's use of it (`child_env`) is the toolbox's.

## The idea

- A sandboxed child gets only the variables the lists name.
- A secret-shaped name stays out unless a user file names it exactly.
- A value that holds a URL with credentials stays out.

## The lists

- `[toolbox] env-default`: exact names, or patterns with a trailing `*`.
  - Only the user's files may set it.
  - The narrowest user file that sets it replaces the list whole (it does not add up).
  - A repo's file that sets it is ignored, with a warning.
  - An empty or missing list passes nothing, with a warning.
- `[toolbox] env-pass`: adds up over all tiers, on top of the default list.
  - A repo's file may name exact names only.
  - A pattern there is ignored, with a warning.
- The user's files are the tiers `env_lists::is_lists_tier` accepts (since v7.10.0).
  - They are tier 1 and 2 (global and global-local).
  - They are tier 2b, the macrospace's `microspace.local.toml`.
  - They are the user's two `macrospace` files.
  - The macrospace's `microspace.toml` (2a) is not one: it is in git.
  - This is not `mcp_config::is_user_tier`, which leaves 2b out.
- `read_env_lists(tiers)` returns `EnvLists` and the warnings.
  - `user_named` holds the exact `env-pass` names of the user's files.

## The filter

- `filter_env(parent, lists)` keeps a variable when, in order:
  - the default or pass list names it
  - it is not secret-shaped, or `user_named` has it
  - its value holds no `scheme://user:pass@` URL
  - it is not a proxy variable (`PROXY`, or a name ending `_PROXY`)
- The path and identity variables (`env_lists::RESERVED`) are never added or dropped here.
- A warning names the variable, never its value.

## Secret names

- `secret_name` is shared with the `[mcp]` checks.
- A name splits at each character that is not a letter or digit.
- It is secret-shaped when a word is one of:
  - KEY, TOKEN, SECRET, PASSWORD, PASSWD, CREDENTIAL, CREDENTIALS
  - AUTH, AUTHORIZATION, COOKIE, BEARER, APIKEY, PAT
- `PAT` is new in v7.7.0.

## Expansion

- `expand_row(value, filtered, parent, warnings)` expands `${NAME}` against the filtered environment.
- A name the filter dropped expands to nothing, with a warning.
- A name the parent never had is an error, as before.
- A row from a user file expands against the unfiltered parent: the caller passes that as `filtered`.

## Where the loaders apply it (since v7.10.0)

- `config_tiers::sandbox_tiers` reads the lists from its tiers and filters the outside environment.
  - A repo's file (not a user's) expands its `[toolbox.env]` rows against the filtered environment.
  - That environment is the filtered names, `RESERVED`, and the rows run so far.
  - A dropped name is empty, with a warning, in a text row.
  - A path row that quotes one is left out (since v7.10.1), with a warning, so no tool gets `/x` for `${X}/x`.
  - An `unset` row of a dropped name leaves it empty for the rows after it, never the real value.
  - A user's file expands against the whole environment.
  - `tiered_chain` and `load_toolbox_chain` go through it.
- `toolbox_config::load_toolbox_session(root)` returns the rules, the rows and the lists, from the same `tier_files`.
  - A caller that filters (`--shell`, a row's source) uses these lists.
- `mcp_config::mcp_servers` expands a server a space defines against the filtered environment, with a dropped name empty.
  - It warns of each dropped `${NAME}` (since v7.10.1), naming the server and the key, never the value.
  - A server a user defines, in tiers 1, 2 or 2b (`is_lists_tier`), gets the whole environment.
  - An OK's `in` path keeps the whole environment.
- Left as before: the `${NAME}` of a rule's path expands from the whole environment.
- `--export-env` prints a repo row that quotes a secret as empty.

## The wire

- `--env-lists <JSON>` is `EnvLists` as JSON (`lists_to_json`, `lists_from_json`).
- A toolbox that reads it reports `env-lists` (`TOOLBOX_FEATURE_ENV_LISTS`) in `--features`.
- A harness sends it only to a toolbox that reports the feature.
- A toolbox with no flag reads the chain itself.
