//! OpenAI (and any OpenAI-compatible) chat-completions agent.

use crate::adapter::{build_user_prompt, Agent, AgentConfig, ModelError, ACTION_SCHEMA_DOC};
use async_trait::async_trait;
use cna_engine::{Action, ActionError, Observation};
use serde_json::json;

pub struct OpenAiAgent {
    name: String,
    model: String,
    base_url: String,
    api_key: String,
    temperature: f32,
    json_mode: bool,
    max_tokens: Option<u32>,
    reasoning_effort: Option<String>,
    headers: std::collections::HashMap<String, String>,
    client: reqwest::Client,
}

impl OpenAiAgent {
    pub fn new(config: &AgentConfig) -> Self {
        let base_url = config
            .base_url
            .clone()
            .unwrap_or_else(|| "https://api.openai.com/v1".to_string());
        let api_key = config
            .api_key
            .clone()
            .unwrap_or_else(|| std::env::var("OPENAI_API_KEY").unwrap_or_default());
        OpenAiAgent {
            name: config.name.clone(),
            model: config.model.clone(),
            base_url,
            api_key,
            temperature: config.temperature,
            json_mode: config.json_mode.unwrap_or(true),
            max_tokens: config.max_tokens,
            reasoning_effort: config.reasoning_effort.clone().or_else(|| {
                std::env::var("CNA_REASONING_EFFORT")
                    .ok()
                    .filter(|v| !v.trim().is_empty())
            }),
            headers: config.headers.clone(),
            // A hung socket is worse than a failed call: the run looks alive and
            // produces nothing. Fail the call and let the engine skip the turn.
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(
                    std::env::var("CNA_HTTP_TIMEOUT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(180),
                ))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }
}

#[async_trait]
impl Agent for OpenAiAgent {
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
        let obs_json = serde_json::to_string(obs).map_err(|e| ModelError::Parse(e.to_string()))?;
        let mut body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": ACTION_SCHEMA_DOC},
                {"role": "user", "content": build_user_prompt(&obs_json, feedback, context)},
            ]
        });
        if let Some(limit) = self.max_tokens {
            body["max_tokens"] = json!(limit);
        }
        // A reasoning model asked to answer with a small JSON array will still
        // spend hundreds of tokens thinking about it. `minimal` is the lowest the
        // gateway honours, and measured, it turns 500 reasoning tokens into 6.
        if let Some(effort) = &self.reasoning_effort {
            body["reasoning_effort"] = json!(effort);
        }
        if self.json_mode {
            body["response_format"] = json!({"type": "json_object"});
        }
        // gpt-5.x reasoning models reject temperature=0; only send when non-zero.
        if self.temperature > 0.0 {
            body["temperature"] = json!(self.temperature);
        }

        if let Ok(path) = std::env::var("CNA_DUMP_REQ") {
            let _ = std::fs::write(&path, serde_json::to_vec_pretty(&body).unwrap_or_default());
        }
        if std::env::var("CNA_DEBUG_REQ").is_ok() {
            eprintln!(
                "cna-bench: request to {} body {} bytes",
                self.base_url,
                serde_json::to_vec(&body).map(|b| b.len()).unwrap_or(0)
            );
        }
        // A gateway that closes an idle keep-alive connection turns into a
        // transport error on the next request. One retry on a fresh connection is
        // the difference between an occasional stalled turn and a stalled game.
        let mut attempt = 0;
        let resp = loop {
            attempt += 1;
            let mut request = self
                .client
                .post(format!("{}/chat/completions", self.base_url.trim_end_matches('/')))
                .bearer_auth(&self.api_key);
            for (name, value) in &self.headers {
                request = request.header(name.as_str(), value.as_str());
            }
            match request.json(&body).send().await {
                Ok(response) => break response,
                Err(error) if attempt < 2 && error.is_connect() => {
                    eprintln!("cna-bench: transport error, retrying on a new connection: {error}");
                }
                Err(error) if attempt < 2 && error.is_request() => {
                    eprintln!("cna-bench: request error, retrying: {error}");
                }
                Err(error) => return Err(ModelError::Http(error.to_string())),
            }
        };

        let status = resp.status();
        if std::env::var("CNA_DEBUG_REQ").is_ok() {
            eprintln!("cna-bench: response {status}");
        }
        let text = resp.text().await.map_err(|e| ModelError::Http(e.to_string()))?;
        if std::env::var("CNA_DEBUG_REQ").is_ok() {
            eprintln!("cna-bench: body {} bytes", text.len());
        }
        if !status.is_success() {
            return Err(ModelError::Api(format!("{status}: {text}")));
        }

        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| ModelError::Parse(e.to_string()))?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| ModelError::Parse("no assistant content".to_string()))?;
        let plan: Vec<Action> = crate::adapter::parse_plan(content)?;
        Ok(plan)
    }

    async fn chat(&self, system: &str, user: &str) -> Result<String, ModelError> {
        let body = json!({
            "model": self.model,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user},
            ]
        });
        if let Ok(path) = std::env::var("CNA_DUMP_REQ") {
            let _ = std::fs::write(&path, serde_json::to_vec_pretty(&body).unwrap_or_default());
        }
        if std::env::var("CNA_DEBUG_REQ").is_ok() {
            eprintln!(
                "cna-bench: request to {} body {} bytes",
                self.base_url,
                serde_json::to_vec(&body).map(|b| b.len()).unwrap_or(0)
            );
        }
        // A gateway that closes an idle keep-alive connection turns into a
        // transport error on the next request. One retry on a fresh connection is
        // the difference between an occasional stalled turn and a stalled game.
        let mut attempt = 0;
        let resp = loop {
            attempt += 1;
            let mut request = self
                .client
                .post(format!("{}/chat/completions", self.base_url.trim_end_matches('/')))
                .bearer_auth(&self.api_key);
            for (name, value) in &self.headers {
                request = request.header(name.as_str(), value.as_str());
            }
            match request.json(&body).send().await {
                Ok(response) => break response,
                Err(error) if attempt < 2 && error.is_connect() => {
                    eprintln!("cna-bench: transport error, retrying on a new connection: {error}");
                }
                Err(error) if attempt < 2 && error.is_request() => {
                    eprintln!("cna-bench: request error, retrying: {error}");
                }
                Err(error) => return Err(ModelError::Http(error.to_string())),
            }
        };
        let status = resp.status();
        let text = resp.text().await.map_err(|e| ModelError::Http(e.to_string()))?;
        if !status.is_success() {
            return Err(ModelError::Api(format!("{status}: {text}")));
        }
        let v: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| ModelError::Parse(e.to_string()))?;
        let content = v["choices"][0]["message"]["content"]
            .as_str()
            .ok_or_else(|| ModelError::Parse("no assistant content".to_string()))?;
        Ok(content.to_string())
    }
}
