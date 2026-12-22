//! Anthropic Messages API agent.

use crate::adapter::{build_user_prompt, Agent, AgentConfig, ModelError, ACTION_SCHEMA_DOC};
use crate::usage::Usage;
use crate::watch::{added_text, is_event_stream, read_events, Thought, Watcher};
use async_trait::async_trait;
use cna_engine::{Action, ActionError, Observation};
use serde_json::json;

pub struct AnthropicAgent {
    name: String,
    model: String,
    api_key: String,
    temperature: f32,
    client: reqwest::Client,
    watcher: Option<Watcher>,
}

impl AnthropicAgent {
    pub fn new(config: &AgentConfig) -> Self {
        let api_key = config
            .api_key
            .clone()
            .unwrap_or_else(|| std::env::var("ANTHROPIC_API_KEY").unwrap_or_default());
        AnthropicAgent {
            name: config.name.clone(),
            model: config.model.clone(),
            api_key,
            temperature: config.temperature,
            client: reqwest::Client::new(),
            watcher: None,
        }
    }

    /// Stream plans to `watcher` as they are written.
    pub fn watched(mut self, watcher: Option<Watcher>) -> Self {
        self.watcher = watcher;
        self
    }

    fn tell(&self, thought: Thought) {
        if let Some(watcher) = &self.watcher {
            watcher(thought);
        }
    }

    /// Pass on one content block, or one piece of it, and return its answer text.
    fn hear(&self, block: &serde_json::Value) -> String {
        if let Some(thinking) = block["thinking"].as_str().filter(|t| !t.is_empty()) {
            self.tell(Thought::Thinking(thinking.to_string()));
        }
        let reply = block["text"].as_str().unwrap_or_default();
        if !reply.is_empty() {
            self.tell(Thought::Reply(reply.to_string()));
        }
        reply.to_string()
    }
}

#[async_trait]
impl Agent for AnthropicAgent {
    fn name(&self) -> &str {
        &self.name
    }

    async fn act(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
    ) -> Result<Vec<Action>, ModelError> {
        self.act_with_context(obs, feedback, None).await
    }

    async fn act_with_context(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        context: Option<&str>,
    ) -> Result<Vec<Action>, ModelError> {
        self.tell(Thought::Asked {
            turn: obs.turn,
            added: added_text(feedback.map(|e| e.to_string()), context),
        });
        let started = std::time::Instant::now();
        let mut usage = serde_json::Value::Null;
        let plan = self.request_plan(obs, feedback, context, &mut usage).await;
        self.tell(Thought::Done {
            usage: Usage::from_anthropic(&usage),
            ms: started.elapsed().as_millis() as u64,
        });
        if let Err(error) = &plan {
            self.tell(Thought::Failed(error.to_string()));
        }
        plan
    }

    async fn chat(&self, system: &str, user: &str) -> Result<String, ModelError> {
        let body = json!({
            "model": self.model,
            "max_tokens": 4096,
            "system": system,
            "messages": [{"role": "user", "content": user}],
        });
        let resp = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| ModelError::Http(e.to_string()))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| ModelError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(ModelError::Api(format!("{status}: {text}")));
        }
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| ModelError::Parse(e.to_string()))?;
        extract_text(&v).ok_or_else(|| ModelError::Parse("no assistant text content".to_string()))
    }
}

impl AnthropicAgent {
    async fn request_plan(
        &self,
        obs: &Observation,
        feedback: Option<&ActionError>,
        context: Option<&str>,
        usage: &mut serde_json::Value,
    ) -> Result<Vec<Action>, ModelError> {
        let obs_json = serde_json::to_string(obs).map_err(|e| ModelError::Parse(e.to_string()))?;
        let mut body = json!({
            "model": self.model,
            "max_tokens": 4096,
            "system": ACTION_SCHEMA_DOC,
            "messages": [
                {"role": "user", "content": build_user_prompt(&obs_json, feedback, context)},
            ]
        });
        // claude-5.x rejects `temperature` entirely; only send it when non-zero.
        if self.temperature > 0.0 {
            body["temperature"] = json!(self.temperature);
        }
        if self.watcher.is_some() {
            body["stream"] = json!(true);
        }

        let resp = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .json(&body)
            .send()
            .await
            .map_err(|e| ModelError::Http(e.to_string()))?;

        let status = resp.status();
        if status.is_success() && is_event_stream(&resp) {
            let mut content = String::new();
            read_events(resp, |event| {
                if event["type"] == "content_block_delta" {
                    content.push_str(&self.hear(&event["delta"]));
                }
                Usage::update_anthropic(usage, &event["message"]["usage"]);
                Usage::update_anthropic(usage, &event["usage"]);
                Ok(())
            })
            .await?;
            return crate::adapter::parse_plan(&content);
        }
        let text = resp.text().await.map_err(|e| ModelError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(ModelError::Api(format!("{status}: {text}")));
        }

        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| ModelError::Parse(e.to_string()))?;
        Usage::update_anthropic(usage, &v["usage"]);
        for block in v["content"].as_array().into_iter().flatten() {
            self.hear(block);
        }
        let content = extract_text(&v)
            .ok_or_else(|| ModelError::Parse("no assistant text content".to_string()))?;
        let plan: Vec<Action> = crate::adapter::parse_plan(&content)?;
        Ok(plan)
    }
}

/// Collect every `text` block from an Anthropic message response. Thinking models
/// emit `content: [{type:"thinking", ...}, {type:"text", ...}]` — the answer is in
/// the `text` block(s), not necessarily `content[0]`.
fn extract_text(v: &serde_json::Value) -> Option<String> {
    let blocks = v["content"].as_array()?;
    let texts: Vec<&str> = blocks
        .iter()
        .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
        .collect();
    if texts.is_empty() {
        None
    } else {
        Some(texts.join(""))
    }
}

#[cfg(test)]
mod tests {
    use super::extract_text;
    use serde_json::json;

    #[test]
    fn extracts_text_after_thinking_block() {
        let v = json!({"content": [
            {"type": "thinking", "thinking": "hmm"},
            {"type": "text", "text": "{\"type\":\"pass\"}"}
        ]});
        assert_eq!(extract_text(&v).unwrap(), "{\"type\":\"pass\"}");
    }

    #[test]
    fn returns_none_when_only_thinking() {
        let v = json!({"content": [{"type": "thinking", "thinking": "hmm"}]});
        assert!(extract_text(&v).is_none());
    }

    #[test]
    fn extracts_plain_text_block() {
        let v = json!({"content": [{"type": "text", "text": "{\"type\":\"endTurn\"}"}]});
        assert_eq!(extract_text(&v).unwrap(), "{\"type\":\"endTurn\"}");
    }
}
