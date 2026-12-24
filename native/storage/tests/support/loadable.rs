//! A model that llama.cpp itself can load, for the trials with its official download.
/// A llama model of one layer, 32 wide, with one token for each byte: enough to
/// load and to answer, never anything sensible. One head: a narrower one does not fit `q8_0`.
pub fn model(context: u32) -> Vec<u8> {
    let tokens: Vec<String> = ["<unk>", "<s>", "</s>"].map(String::from).into_iter().chain((0..256).map(|byte| format!("<0x{byte:02X}>"))).collect();
    let text = |value: &str| [&(value.len() as u64).to_le_bytes()[..], value.as_bytes()].concat();
    let numbers = ["context_length", "embedding_length", "block_count", "feed_forward_length", "attention.head_count"];
    let mut tensors = vec![("token_embd".to_owned(), 2), ("output_norm".to_owned(), 1)];
    tensors.extend([("attn_norm", 1), ("attn_q", 2), ("attn_k", 2), ("attn_v", 2), ("attn_output", 2), ("ffn_norm", 1),
        ("ffn_gate", 2), ("ffn_down", 2), ("ffn_up", 2)].map(|(name, dimensions)| (format!("blk.0.{name}"), dimensions)));
    let mut file = [b"GGUF", &3u32.to_le_bytes()[..], &(tensors.len() as u64).to_le_bytes(), &(numbers.len() as u64 + 5).to_le_bytes()].concat();
    for (key, value) in [("general.architecture", "llama"), ("tokenizer.ggml.model", "llama")] {
        file.extend([text(key), 8u32.to_le_bytes().to_vec(), text(value)].concat());
    }
    for (key, value) in numbers.iter().zip([context, 32, 1, 32, 1]) {
        file.extend([text(&format!("llama.{key}")), 4u32.to_le_bytes().to_vec(), value.to_le_bytes().to_vec()].concat());
    }
    file.extend([text("llama.attention.layer_norm_rms_epsilon"), 6u32.to_le_bytes().to_vec(), 1e-5f32.to_le_bytes().to_vec()].concat());
    // Arrays (9) of text (8) and of numbers (6): the tokens and their scores.
    let array = |key: &str, kind: u32| [text(key), 9u32.to_le_bytes().to_vec(), kind.to_le_bytes().to_vec(), (tokens.len() as u64).to_le_bytes().to_vec()].concat();
    file.extend(array("tokenizer.ggml.tokens", 8));
    for token in &tokens { file.extend(text(token)); }
    file.extend(array("tokenizer.ggml.scores", 6));
    file.extend(0f32.to_le_bytes().repeat(tokens.len()));
    let mut data = Vec::new();
    for (name, dimensions) in tensors {
        let rows = match dimensions { 1 => vec![], _ if name == "token_embd" => vec![tokens.len() as u64], _ => vec![32] };
        let sizes: Vec<u64> = std::iter::once(32).chain(rows).collect();
        file.extend([text(&format!("{name}.weight")), (dimensions as u32).to_le_bytes().to_vec(),
            sizes.iter().flat_map(|size| size.to_le_bytes()).collect(), 0u32.to_le_bytes().to_vec(), (data.len() as u64).to_le_bytes().to_vec()].concat());
        data.extend(0.01f32.to_le_bytes().repeat(sizes.iter().product::<u64>() as usize));
    }
    file.resize(file.len().next_multiple_of(32), 0);
    file.extend(data);
    file
}
