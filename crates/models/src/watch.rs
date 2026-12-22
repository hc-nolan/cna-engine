//! Watching a model answer: its reasoning and reply, as they arrive.

use crate::adapter::ModelError;
use crate::usage::Usage;
use serde_json::Value;
use std::sync::Arc;

/// One step of a model call, in the order it happened.
#[derive(Debug, Clone, PartialEq)]
pub enum Thought {
    /// A new request went out. `added` is what it carried besides the
    /// observation: recalled memory, or a note about the last plan.
    Asked { turn: u32, added: Option<String> },
    /// More of the model's reasoning, for providers that share it.
    Thinking(String),
    /// More of the answer itself.
    Reply(String),
    /// The connection failed and the same request is being sent again.
    Retrying(String),
    /// The call is over, whether it worked or not: what it used, if the provider
    /// said, and how long it took.
    Done { usage: Option<Usage>, ms: u64 },
    /// The call ended without a usable plan.
    Failed(String),
}

pub type Watcher = Arc<dyn Fn(Thought) + Send + Sync>;

/// What a request adds to the observation, as one text.
pub(crate) fn added_text(feedback: Option<String>, context: Option<&str>) -> Option<String> {
    let parts: Vec<String> = context
        .map(|c| c.trim().to_string())
        .into_iter()
        .chain(feedback.map(|e| format!("Your previous action was illegal: {e}")))
        .filter(|part| !part.is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// Whether the gateway streamed. Some ignore `stream` and send one JSON body.
pub(crate) fn is_event_stream(response: &reqwest::Response) -> bool {
    response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.to_ascii_lowercase().contains("text/event-stream"))
}

/// Read a server-sent event stream, handing each `data:` JSON value to `on_event`.
pub(crate) async fn read_events(
    mut response: reqwest::Response,
    mut on_event: impl FnMut(&Value) -> Result<(), ModelError> + Send,
) -> Result<(), ModelError> {
    let mut lines = Lines::default();
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|e| ModelError::Http(e.to_string()))?;
        let ended = chunk.is_none();
        // The last line may come without a newline.
        lines.buffer.extend_from_slice(chunk.as_deref().unwrap_or(b"\n"));
        while let Some(line) = lines.next() {
            let Some(data) = line.strip_prefix("data:").map(str::trim) else {
                continue;
            };
            if data == "[DONE]" {
                return Ok(());
            }
            if let Ok(event) = serde_json::from_str::<Value>(data) {
                if let Some(error) = event.get("error").filter(|e| !e.is_null()) {
                    return Err(ModelError::Api(error.to_string()));
                }
                on_event(&event)?;
            }
        }
        if ended {
            return Ok(());
        }
    }
}

/// Whole lines out of chunks that split anywhere, even inside a character.
#[derive(Default)]
struct Lines {
    buffer: Vec<u8>,
}

impl Lines {
    fn next(&mut self) -> Option<String> {
        let end = self.buffer.iter().position(|b| *b == b'\n')?;
        let line: Vec<u8> = self.buffer.drain(..=end).collect();
        Some(String::from_utf8_lossy(&line).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_split_inside_a_character_is_read_whole() {
        let mut lines = Lines::default();
        let text = "data: é\r\nda".as_bytes();
        lines.buffer.extend_from_slice(&text[..7]);
        assert_eq!(lines.next(), None);
        lines.buffer.extend_from_slice(&text[7..]);
        assert_eq!(lines.next().as_deref(), Some("data: é"));
        assert_eq!(lines.next(), None);
    }

    #[test]
    fn added_text_skips_what_is_empty() {
        assert_eq!(added_text(None, Some("  ")), None);
        assert_eq!(
            added_text(Some("NoFuel".to_string()), Some("hold Tobruk")).as_deref(),
            Some("hold Tobruk\n\nYour previous action was illegal: NoFuel")
        );
    }
}
