# Provider display names and the model on the wire

Covers the two optional fields MICA sends so a client need not guess a name from the label. The config key and the clients' lines are the repos' own designs.


## The fields (since v7.17.0)

- **`provider-changed.display_name`:** the provider's name as a person reads it
  - `Claude Code`, `Anthropic API`, `OpenAI API`, `Fireworks`, `Z.ai`
  - left out when unknown
- **`provider-changed.model`:** the model's whole id (`ui_events::Event::ProviderChanged`)
  - `claude-opus-5-5`, `accounts/fireworks/models/glm-5p3-flash`
  - left out when unknown
- **The summary** (`agents::SummaryFields`): `provider_display_name` and `model`, copied by the macro harness as it copies `tier` and `account`


## Readers

- **`name` stays the label:** it is shown as it is and never parsed
- **`display_name` first:** a client shows it when present, else its own guess from `name` (an older MICA sends none)
- **The model:** a client shows the last `/` segment of `model`; the wire keeps the whole id
- **Untrusted text:** `display_name` comes from the user's config and `model` from a provider
  - readers show them truncated and drop control characters
  - maha caps them as it caps `tier` (`SUMMARY_TEXT_MAX`)
- **Additive:** both are optional on decode and left out on encode, so no `CORE_PROTOCOL` bump
