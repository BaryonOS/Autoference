//! The official llama.cpp download, from Autoference's own copy. The package
//! workflow fetches it, checks its digest and runs this on a clean Ubuntu.
#![cfg(target_os = "linux")]
use autoference_storage::runtime_trust::offer_import;
use std::io::{Read, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// A llama model of one layer, 32 wide with 32 tokens: enough to load.
fn tiny_model() -> Vec<u8> {
    let text = |value: &str| [&(value.len() as u64).to_le_bytes()[..], value.as_bytes()].concat();
    let numbers = ["context_length", "embedding_length", "block_count", "feed_forward_length", "attention.head_count"];
    let mut tensors = vec![("token_embd".to_owned(), 2), ("output_norm".to_owned(), 1)];
    tensors.extend([("attn_norm", 1), ("attn_q", 2), ("attn_k", 2), ("attn_v", 2), ("attn_output", 2), ("ffn_norm", 1),
        ("ffn_gate", 2), ("ffn_down", 2), ("ffn_up", 2)].map(|(name, dimensions)| (format!("blk.0.{name}"), dimensions)));
    let mut file = [b"GGUF", &3u32.to_le_bytes()[..], &(tensors.len() as u64).to_le_bytes(), &(numbers.len() as u64 + 5).to_le_bytes()].concat();
    for (key, value) in [("general.architecture", "llama"), ("tokenizer.ggml.model", "llama")] {
        file.extend([text(key), 8u32.to_le_bytes().to_vec(), text(value)].concat());
    }
    for (key, value) in numbers.iter().zip([64u32, 32, 1, 32, 2]) {
        file.extend([text(&format!("llama.{key}")), 4u32.to_le_bytes().to_vec(), value.to_le_bytes().to_vec()].concat());
    }
    file.extend([text("llama.attention.layer_norm_rms_epsilon"), 6u32.to_le_bytes().to_vec(), 1e-5f32.to_le_bytes().to_vec()].concat());
    // Arrays (9) of text (8) and of numbers (6): the tokens and their scores.
    let array = |key: &str, kind: u32| [text(key), 9u32.to_le_bytes().to_vec(), kind.to_le_bytes().to_vec(), 32u64.to_le_bytes().to_vec()].concat();
    file.extend(array("tokenizer.ggml.tokens", 8));
    for token in ["<unk>", "<s>", "</s>", "<0x0A>"].map(String::from).into_iter().chain((4..32).map(|n| format!("t{n}"))) {
        file.extend(text(&token));
    }
    file.extend(array("tokenizer.ggml.scores", 6));
    file.extend(0f32.to_le_bytes().repeat(32));
    let mut data = Vec::new();
    for (name, dimensions) in tensors {
        file.extend([text(&format!("{name}.weight")), (dimensions as u32).to_le_bytes().to_vec(),
            32u64.to_le_bytes().repeat(dimensions), 0u32.to_le_bytes().to_vec(), (data.len() as u64).to_le_bytes().to_vec()].concat());
        data.extend(0.01f32.to_le_bytes().repeat(32usize.pow(dimensions as u32)));
    }
    file.resize(file.len().next_multiple_of(32), 0);
    file.extend(data);
    file
}

#[test]
#[ignore = "needs AUTOFERENCE_OFFICIAL_SERVER, the llama-server of the unpacked official download"]
fn the_official_download_starts_from_the_imported_copy() {
    let server = PathBuf::from(std::env::var_os("AUTOFERENCE_OFFICIAL_SERVER").expect("set AUTOFERENCE_OFFICIAL_SERVER"));
    let base = std::env::var_os("XDG_RUNTIME_DIR").or(std::env::var_os("HOME")).unwrap();
    let folder = PathBuf::from(base).join(format!("autoference-official-{}", std::process::id()));
    std::fs::DirBuilder::new().mode(0o700).create(&folder).unwrap();
    let runtimes = folder.join("runtimes");
    offer_import(&server, &runtimes, Instant::now() + Duration::from_secs(60), &Default::default()).unwrap();
    let copy = std::fs::read_dir(&runtimes).unwrap().next().unwrap().unwrap().path();
    let model = folder.join("tiny.gguf");
    std::fs::write(&model, tiny_model()).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = Command::new(copy.join("llama-server")).arg("--model").arg(&model)
        .args(["--device", "none", "--host", "127.0.0.1", "--port", &port.to_string(), "--no-webui", "--ctx-size", "64"])
        .env_clear().current_dir("/").stdin(Stdio::null()).spawn().unwrap();
    let end = Instant::now() + Duration::from_secs(60);
    // Healthy only after the model is loaded, which needs a processor backend.
    let healthy = loop {
        if child.try_wait().unwrap().is_some() || Instant::now() > end {
            break false;
        }
        let mut answer = String::new();
        if let Ok(mut stream) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            let _ = stream.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            let _ = stream.read_to_string(&mut answer);
        }
        if answer.starts_with("HTTP/1.1 200") {
            break true;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = child.kill();
    let _ = child.wait();
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(healthy, "the copy did not load a model");
}
