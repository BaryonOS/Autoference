//! The stand-in for llama-server of both fixtures; not an example of its own.
use autoference_core::v6_workload::{prompt_text, required_requests, Phase};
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
    let final_requests = required_requests(Phase::Final);
    let mut cold = 0;
    let mut quality = 0;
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
            line if line.starts_with("post /v1/chat/completions ") && keyed => {
                match quality_reply(quality, &body).filter(|_| cold == final_requests.len()) {
                    Some(answer) => {
                        quality += 1;
                        reply("200 OK", &answer.to_string())
                    }
                    None => reply("400 Bad Request", "{}"),
                }
            }
            line if line.starts_with("post /completion ") && keyed => {
                on_completion();
                let length = body["prompt"].as_array().filter(|ids| {
                    ids.len() <= tokens.len() && ids.iter().zip(&tokens).all(|(id, &expected)| id.as_i64() == Some(expected))
                }).map(Vec::len);
                let shape = (length, body["n_predict"].as_u64(), body["cache_prompt"].as_bool());
                if shape == (Some(64), Some(8), Some(false)) {
                    cold = 0;
                    quality = 0;
                }
                cold = match final_requests.get(cold) {
                    Some(r) if shape == (Some(r.prompt_tokens() as usize), Some(r.generated_tokens().into()), Some(false)) => cold + 1,
                    _ => 0,
                };
                match shape {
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

// Independent adapter.py quality requests. The wrong arithmetic answer
// distinguishes a measured failure from a missing result.
fn quality_reply(index: usize, body: &Value) -> Option<Value> {
    let recall;
    let (prompt, answer) = match index {
        0 => ("Calculate 137 * 19. Return only the integer, no explanation.", "0"),
        1 => ("Return exactly this string, with no punctuation or quotes: QUARTZ-739", "QUARTZ-739"),
        2 => ("Return only a Rust function named twice that takes x: i32 and returns i32, with body x * 2. No Markdown.", "fn twice(x: i32) -> i32 { x * 2 }"),
        3 => ("All Daxes are Mips. No Mips are Rols. Can any Dax be a Rol? Return only NO or YES.", "NO"),
        4 => ("Refactor the Rust function fn positive(x: i32) -> bool { if x > 0 { true } else { false } } into a function with one Boolean expression. Return only the Rust function.", "fn positive(x: i32) -> bool { x > 0 }"),
        5 => {
            let filler = (0..160).map(|i| format!("Entry {i} records a normal observation of a weather instrument."))
                .collect::<Vec<_>>().join(" ");
            recall = format!("The access code for this archive is NEBULA-4831. {filler}\nWhat is the access code? Return only the exact code.");
            (recall.as_str(), "NEBULA-4831")
        }
        6 => ("Call get_value with key alpha. Do not invent a result.", ""),
        _ => return None,
    };
    let mut expected = json!({"messages":[{"role":"user","content":prompt}],
        "temperature":0,"seed":74123,"max_tokens":384});
    let choice = if index == 6 {
        expected["tools"] = json!([{"type":"function","function":{"name":"get_value","description":"Get a value",
            "parameters":{"type":"object","properties":{"key":{"type":"string"}},"required":["key"]}}}]);
        expected["tool_choice"] = json!("auto");
        json!({"finish_reason":"tool_calls","message":{"role":"assistant","content":null,
            "tool_calls":[{"id":"fixture","type":"function","function":{"name":"get_value","arguments":r#"{"key":"alpha"}"#}}]}})
    } else {
        expected["stream"] = json!(false);
        json!({"finish_reason":"stop","message":{"role":"assistant","content":answer}})
    };
    (body == &expected).then(|| json!({"choices":[choice],"usage":{"prompt_tokens":if index == 5 { 1600 } else { 32 }}}))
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
