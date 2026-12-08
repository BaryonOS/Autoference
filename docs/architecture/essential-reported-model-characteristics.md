# Essential C2 — reported model characteristics

This slice extends the existing, explicitly invoked, bounded local provider inventory. It uses no new endpoint, dependency, renderer network authority, model load, download, cloud request or execution. Metadata is still untrusted provider-reported information, never evidence for the C1 recommendation gate.

Ollama GET /api/tags exposes a parameter-size label and quantization information; it does not establish maximum context, input modalities or tool use. LM Studio GET /api/v1/models documents model type, format, parameter-size label, maximum context length, bits per weight, and LLM vision/tool-use capabilities. Normalize these optional fields; malformed/missing values remain unknown. Generic OpenAI-compatible responses stay unidentified and unknown. Report only bounded display values, do not forward raw configuration, paths, instance identifiers or descriptions. Maximum context is not currently allocated context, provider bits per weight do not establish memory requirements, and reported capability is not task/language suitability or qualified evidence. Size values outside JavaScript's safe integer range are rejected rather than rounded.

The bilingual Orbitaal model inventory renders the reported fields and explicit uncertainty using text nodes. The existing IPC schema is extended additively; there is still no verified recommendation, installation or execution action. Two synthetic Rust regression tests cover normalization, unknown values, privacy and the evidence boundary. Existing locked native and TypeScript CI must verify this implementation. No physical or live provider test is claimed.

Official API references:
- Ollama. (n.d.). List models. https://docs.ollama.com/api/tags
- LM Studio. (n.d.). List your models. https://lmstudio.ai/docs/developer/rest/list

Next work: safe independent local GGUF/model content verification; reviewed HTTPS catalogue transport and lockfile generation; actual task/language/runtime/resource/qualified-evidence acquisition for the advisor. Ollama's official API documents local model inventory and pull, but an official comprehensive public library-search API has not been verified. Do not treat an undocumented endpoint or third-party HTML scraper as a stable official API; document the public library fallback at https://ollama.com/library.
