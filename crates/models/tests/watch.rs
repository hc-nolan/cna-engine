//! A watched agent streams its plan, against a gateway on this machine.

use cna_engine::{Action, GameState, Side};
use cna_models::{build_watched_agent, Agent, AgentConfig, ModelError, Provider, Thought, Usage, Watcher};
use parking_lot::Mutex;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Answer one request with each of `bodies`, in pieces that ignore line ends, and return
/// what was asked.
async fn gateway(content_type: &'static str, bodies: Vec<String>) -> (String, tokio::task::JoinHandle<String>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let served = tokio::spawn(async move {
        let mut requests = String::new();
        for body in bodies {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 65536];
            loop {
                let n = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..n]);
                let text = String::from_utf8_lossy(&request).to_string();
                let Some(end) = text.find("\r\n\r\n") else { continue };
                let length: usize = text[..end]
                    .lines()
                    .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                    .unwrap();
                if request.len() >= end + 4 + length {
                    break;
                }
            }
            let head = format!("HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\nconnection: close\r\n\r\n");
            socket.write_all(head.as_bytes()).await.unwrap();
            for piece in body.as_bytes().chunks(17) {
                socket.write_all(piece).await.unwrap();
                socket.flush().await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            requests.push_str(&String::from_utf8_lossy(&request));
        }
        requests
    });
    (url, served)
}

async fn ask(content_type: &'static str, body: String) -> (Result<Vec<Action>, ModelError>, Vec<Thought>, String) {
    ask_with(content_type, vec![body], None).await
}

async fn ask_with(content_type: &'static str, bodies: Vec<String>, json_mode: Option<bool>) -> (Result<Vec<Action>, ModelError>, Vec<Thought>, String) {
    let (url, served) = gateway(content_type, bodies).await;
    let config = AgentConfig {
        provider: Provider::OpenAiCompatible,
        base_url: Some(url),
        api_key: Some("key".to_string()),
        json_mode,
        ..AgentConfig::mock("watched")
    };
    let thoughts = Arc::new(Mutex::new(Vec::new()));
    let sink = thoughts.clone();
    let watcher: Watcher = Arc::new(move |thought| sink.lock().push(thought));
    let agent: Box<dyn Agent> = build_watched_agent(&config, Some(watcher));
    let obs = GameState::new(cna_engine::compass_scenario(), 7).observation(Side::Axis);
    let plan = agent.act_with_context(&obs, None, Some("hold Tobruk")).await;
    let heard = thoughts.lock().clone();
    (plan, heard, served.await.unwrap())
}

fn event(delta: serde_json::Value) -> String {
    format!("data: {}\n\n", serde_json::json!({ "choices": [{ "delta": delta }] }))
}

fn asked() -> Thought {
    Thought::Asked { turn: 1, added: Some("hold Tobruk".to_string()) }
}

#[tokio::test]
async fn a_streamed_plan_is_heard_as_it_arrives() {
    let body = [
        ": keep-alive\n\n".to_string(),
        event(serde_json::json!({"role": "assistant", "content": ""})),
        event(serde_json::json!({"reasoning_content": "Hold é", "reasoning": "Hold é"})),
        event(serde_json::json!({"reasoning": " Tobruk"})),
        event(serde_json::json!({"content": "[{\"type\":"})),
        event(serde_json::json!({"content": "\"endTurn\"}]"})),
        format!("data: {}\n\ndata: [DONE]\n\n", serde_json::json!({ "choices": [], "usage": {
            "prompt_tokens": 900, "completion_tokens": 60, "cost": 0.002,
            "prompt_tokens_details": { "cached_tokens": 400 },
            "completion_tokens_details": { "reasoning_tokens": 50 } } })),
    ]
    .concat();
    let (plan, mut heard, request) = ask("text/event-stream; charset=utf-8", body).await;
    assert!(matches!(plan.unwrap()[..], [Action::EndTurn]));
    let used = Usage { input: 900, cached: 400, output: 60, reasoning: 50, cost: Some(0.002) };
    assert!(matches!(heard.pop(), Some(Thought::Done { usage: Some(usage), .. }) if usage == used));
    assert_eq!(
        heard,
        vec![
            asked(),
            Thought::Thinking("Hold é".to_string()),
            Thought::Thinking(" Tobruk".to_string()),
            Thought::Reply("[{\"type\":".to_string()),
            Thought::Reply("\"endTurn\"}]".to_string()),
        ]
    );
    assert!(request.contains("\"stream\":true"));
    assert!(request.contains("\"include_usage\":true"));
}

#[tokio::test]
async fn a_gateway_that_does_not_stream_still_works() {
    let body = serde_json::json!({ "choices": [{ "message": {
        "reasoning_content": "Wait.", "content": "[{\"type\":\"endTurn\"}]" } }] });
    let (plan, heard, _) = ask("application/json", body.to_string()).await;
    assert!(matches!(plan.unwrap()[..], [Action::EndTurn]));
    assert_eq!(heard[1..3], [Thought::Thinking("Wait.".into()), Thought::Reply("[{\"type\":\"endTurn\"}]".into())]);
    assert!(matches!(heard[3..], [Thought::Done { usage: None, .. }]));
}

#[tokio::test]
async fn an_error_inside_the_stream_fails_the_call() {
    let body = "data: {\"error\":{\"message\":\"overloaded\"}}\n\n".to_string();
    let (plan, heard, _) = ask("text/event-stream", body).await;
    assert!(matches!(plan, Err(ModelError::Api(_))));
    assert!(matches!(heard.last(), Some(Thought::Failed(reason)) if reason.contains("overloaded")));
    assert_eq!(heard.iter().filter(|t| matches!(t, Thought::Done { .. })).count(), 1);
}

#[tokio::test]
async fn reasoning_is_handed_back_when_the_answer_is_no_plan() {
    let first = [
        event(serde_json::json!({"reasoning": "Settle on Sollum"})),
        event(serde_json::json!({"content": "{\"type\":\"json_object\"}"})),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let second = event(serde_json::json!({"content": "[{\"type\":\"endTurn\"}]"}));
    let (plan, heard, requests) = ask_with("text/event-stream", vec![first, second], None).await;
    assert!(matches!(plan.unwrap()[..], [Action::EndTurn]));
    assert_eq!(heard.iter().filter(|t| matches!(t, Thought::Asked { .. })).count(), 2);
    assert_eq!(requests.matches("Settle on Sollum").count(), 1);
    assert!(!requests.contains("response_format"));
}

#[tokio::test]
async fn json_mode_asks_for_an_object_around_the_plan() {
    let body = event(serde_json::json!({"content": "{\"actions\":[{\"type\":\"endTurn\"}]}"}));
    let (plan, _, request) = ask_with("text/event-stream", vec![body], Some(true)).await;
    assert!(matches!(plan.unwrap()[..], [Action::EndTurn]));
    assert!(request.contains("response_format"));
    assert!(request.contains("This replaces the bare array"));
}
