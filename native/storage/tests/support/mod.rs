use autoference_core::runtime::REFERENCE_CONTEXT;

/// The dense GGUF header of `cpu_reference_delegated.rs`; no tensor data.
pub fn model() -> Vec<u8> {
    fn string(v: &mut Vec<u8>, s: &str) {
        v.extend((s.len() as u64).to_le_bytes());
        v.extend(s.as_bytes());
    }
    let u32b = |v: &mut Vec<u8>, n: u32| v.extend(n.to_le_bytes());
    let mut v = b"GGUF".to_vec();
    u32b(&mut v, 3);
    v.extend(1u64.to_le_bytes());
    v.extend(6u64.to_le_bytes());
    string(&mut v, "general.architecture");
    u32b(&mut v, 8);
    string(&mut v, "llama");
    for (key, n) in [
        ("llama.context_length", REFERENCE_CONTEXT),
        ("llama.block_count", 1),
        ("llama.attention.head_count", 4),
        ("llama.attention.head_count_kv", 1),
        ("llama.embedding_length", 128),
    ] {
        string(&mut v, key);
        u32b(&mut v, 4);
        u32b(&mut v, n);
    }
    string(&mut v, "a");
    u32b(&mut v, 1);
    v.extend(32u64.to_le_bytes());
    u32b(&mut v, 2);
    v.extend(0u64.to_le_bytes());
    v.resize((v.len() + 31) & !31, 0);
    v.resize(v.len() + 18, 0);
    v
}
