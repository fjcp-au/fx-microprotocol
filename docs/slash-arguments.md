# Slash-command arguments in the hello

Covers `ui.arguments` of the `hello` event (since v7.18.0). It leaves the commands themselves to the host.

- **What it is:** a map from a command's name (no `/`) to the values its first argument takes.
- **Use:** a front end completes the first argument of a slash command from it.
- **Short forms are keys too:** `rename` and `delete` have their own entries, beside the long names, each with its command's values.
  - A client looks up the command as typed.
  - It never needs to map a short form to a canonical name.
- **Agents:** `current` heads the list of every command that takes an agent.
- **`completions`** keeps its meaning: the command names.
- **Left out when empty:** an older host's hello decodes with no entries.
- **A command with no entry** completes nothing for its first argument.
- **The list is as the host knows it at the hello:** a client does not refresh it.
