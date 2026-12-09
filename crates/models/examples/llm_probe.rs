//! Minimal check that a gateway answers this process at all: post a body, print
//! status and size. `cargo run -p cna-models --example llm_probe -- <url> <key-file> <body.json>`
use std::time::Instant;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let url = args.next().expect("url");
    let key_path = args.next().expect("key file");
    let body_path = args.next().expect("body.json");
    let key = std::fs::read_to_string(key_path)?.trim().to_string();
    let body: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(body_path)?)?;

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(
            std::env::var("PROBE_TIMEOUT").ok().and_then(|v| v.parse().ok()).unwrap_or(180),
        ))
        .build()?;
    let started = Instant::now();
    let request = client
        .post(&url)
        .bearer_auth(&key)
        .header("x-opencode-session", "probe-rust")
        .json(&body);
    println!("sending {} bytes", serde_json::to_vec(&body)?.len());
    match request.send().await {
        Ok(response) => {
            let status = response.status();
            let bytes = response.bytes().await?;
            println!("status {status} after {:?}, {} bytes", started.elapsed(), bytes.len());
            println!("first 120: {}", String::from_utf8_lossy(&bytes[..bytes.len().min(120)]));
        }
        Err(error) => println!("error after {:?}: {error}", started.elapsed()),
    }
    Ok(())
}
