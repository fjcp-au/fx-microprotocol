//! An inference provider, resolved: everything a core needs to talk to it.
//! microharness resolves it from config (and credentials) and hands it to the
//! micro core over the core protocol; the core never reads config itself.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApiProvider {
    /// the binding's label, which the harness shows (`provider-changed`'s
    /// `name`): a shorthand's name, which is the config's `[inference]
    /// provider` key and the credentials.toml `[inference.providers.<name>]`
    /// section for a table that is its own shorthand, else
    /// `<provider>/<model name>`. A core shows it and does not parse it
    pub name: String,
    /// "openai-chat-completions" | "anthropic-messages"
    pub protocol: String,
    /// "bearer" | "x-api-key" | "api-key"
    pub auth: String,
    pub api_url: String,
    pub model: String,
    pub api_key: Option<String>,
    pub anthropic_max_tokens: Option<i64>,
    pub openai_service_tier: Option<String>,
    /// extra static headers; override protocol defaults (e.g. anthropic-version)
    pub headers: Vec<(String, String)>,
    /// send x-session-affinity --- fireworks replica pinning for the prompt cache
    pub fireworks_session_affinity: bool,
    pub anthropic_effort: Option<String>,
    /// the Messages API's `thinking` object, as given (e.g. {"type": "adaptive",
    /// "display": "summarized"}); None sends no `thinking` field
    #[serde(default)]
    pub anthropic_thinking: Option<serde_json::Value>,
    pub openai_reasoning_effort: Option<String>,
    /// the Anthropic prompt cache's lifetime, sent as `cache_control.ttl`:
    /// `"5m"` or `"1h"` (passed through as given). None (absent on the wire,
    /// and omitted when None): the core's default, today 5m
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anthropic_cache_ttl: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_cache_ttl_is_optional_and_omitted_when_none() {
        let line = json!({"name": "a", "protocol": "anthropic-messages", "auth": "x-api-key", "api_url": "u", "model": "m",
                          "api_key": null, "anthropic_max_tokens": null, "openai_service_tier": null, "headers": [],
                          "fireworks_session_affinity": false, "anthropic_effort": null, "anthropic_thinking": null,
                          "openai_reasoning_effort": null});
        // a harness that doesn't send it: None, and None is left out
        let p: ApiProvider = serde_json::from_value(line.clone()).unwrap();
        assert_eq!(p.anthropic_cache_ttl, None);
        assert_eq!(serde_json::to_value(&p).unwrap(), line);
        let hour = ApiProvider { anthropic_cache_ttl: Some("1h".into()), ..p };
        let sent = serde_json::to_value(&hour).unwrap();
        assert_eq!(sent["anthropic_cache_ttl"], "1h");
        assert_eq!(serde_json::from_value::<ApiProvider>(sent).unwrap(), hour);
    }
}
