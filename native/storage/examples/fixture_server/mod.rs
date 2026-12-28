//! The stand-in for llama-server of both fixtures; not an example of its own.
use autoference_core::v6_workload::prompt_text;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};

/// Answers on `listener` until it is ended. `on_props` runs for each keyed
/// properties request, `on_completion` before each completion.
pub fn serve(listener: &TcpListener, key: &str, on_props: impl Fn(), on_completion: impl Fn()) -> Result<(), ()> {
    let bearer = format!("authorization: bearer {key}");
    let wrong_context = std::env::current_exe().map_err(drop)?.with_file_name("wrong-context").exists();
    let context = if wrong_context { 4096 } else { autoference_core::runtime::REFERENCE_CONTEXT };
    let props = json!({"total_slots":1,"default_generation_settings":{"n_ctx":context}}).to_string();
    // Keep the original 2100 IDs for the 2048 prefix fixture. Each prompt
    // has extra IDs so the client must still truncate to the exact length.
    let tokens: Vec<i64> = (0..8192 + 52).map(|i| 3 * i + 1).collect();
    let prompts = [64, 512, 2048, 8192].map(|n| {
        (n as usize, json!({"content": prompt_text(n), "add_special": true}))
    });
    let verify: Value = serde_json::from_str(VERIFY).map_err(drop)?;
    let mut repeated = false;
    let vectors: Value = serde_json::from_str(VECTORS).map_err(drop)?;
    for peer in listener.incoming() {
        let Ok(mut peer) = peer else { continue };
        let (head, body) = read_request(&mut peer);
        let head = head.to_ascii_lowercase();
        let body: Value = serde_json::from_slice(&body).unwrap_or_default();
        let keyed = head.lines().any(|line| line.trim() == bearer);
        let response = match head.lines().next().unwrap_or_default() {
            line if line.starts_with("get /health ") => reply("200 OK", "{}"),
            line if line.starts_with("get /props ") && keyed => {
                on_props();
                reply("200 OK", &props)
            }
            line if line.starts_with("post /tokenize ") && keyed => {
                if let Some((n, _)) = prompts.iter().find(|(_, request)| request == &body) {
                    reply("200 OK", &json!({"tokens": tokens[..*n + 52]}).to_string())
                } else {
                    reply("400 Bad Request", "{}")
                }
            }
            line if line.starts_with("post /completion ") && keyed => {
                on_completion();
                let length = body["prompt"].as_array().filter(|ids| {
                    ids.len() <= tokens.len() && ids.iter().zip(&tokens).all(|(id, &expected)| id.as_i64() == Some(expected))
                }).map(Vec::len);
                match (length, body["n_predict"].as_u64(), body["cache_prompt"].as_bool()) {
                    (Some(2048), Some(8), Some(true)) => reply("200 OK", &step(&vectors, "populate")),
                    (Some(2048), Some(64), Some(true)) => reply("200 OK", &step(&vectors, "warm")),
                    (Some(2048), Some(64), Some(false)) => reply("200 OK", &step(&vectors, "cold")),
                    (Some(8192), Some(64), Some(false)) => {
                        let cold = step(&vectors, "cold").replacen(r#""prompt_n":2048"#, r#""prompt_n":8192"#, 1);
                        reply("200 OK", &cold)
                    }
                    // Screen uses the first two Verify requests. A new warm-up
                    // restarts the sequence for the next measured phase.
                    (Some(64), Some(8), Some(false)) | (Some(512), Some(64), Some(false)) => {
                        let index: usize = if length == Some(64) { 0 } else if repeated { 2 } else { 1 };
                        repeated = index != 0;
                        reply("200 OK", verify["requests"][index]["body"].as_str().ok_or(())?)
                    }
                    _ => reply("400 Bad Request", "{}"),
                }
            }
            _ => reply("401 Unauthorized", "{}"),
        };
        let _ = peer.write_all(response.as_bytes());
    }
    Ok(())
}

/// The head, lowercased by the caller, and the body.
fn read_request(peer: &mut TcpStream) -> (String, Vec<u8>) {
    let (mut raw, mut byte) = (Vec::new(), [0; 1]);
    while !raw.ends_with(b"\r\n\r\n") && raw.len() < 16 * 1024 && peer.read(&mut byte).unwrap_or(0) == 1 {
        raw.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&raw).into_owned();
    let length = head
        .lines()
        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_owned()))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0usize);
    let mut body = Vec::new();
    let _ = peer.take(length.min(1 << 20) as u64).read_to_end(&mut body);
    (head, body)
}

fn reply(status: &str, body: &str) -> String {
    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

const VERIFY: &str = include_str!("../../../contracts/tests/fixtures/o03_1_v6_verify_records.json");
const VECTORS: &str = include_str!("../../../contracts/tests/fixtures/o03_1_repetition_vectors.json");

/// The first repetition's Python-generated SSE body for `phase`.
fn step(vectors: &Value, phase: &str) -> String {
    let steps = vectors["steps"].as_array().into_iter().flatten();
    steps.filter(|s| s["phase"] == phase).find_map(|s| s["body"].as_str()).unwrap_or_default().to_owned()
}
