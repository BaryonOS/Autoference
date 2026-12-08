# Essential C4 — bounded public catalogue boundary

Status: proposed native policy and offline response projection, not a live catalogue transport or a qualified model advisor.

The catalogue is a distinct, explicit user action. The portable Rust module creates a fixed GET preview and a one-use in-memory authorization marker. It accepts no free-form query, inventory, hardware, saved preferences, prompts, paths or participant/device identifiers. The initial request is a non-personalized, bounded GGUF-tagged Hub page, with at most 32 entries and 256 KiB of response bytes. No automatic pagination. The Ollama fallback remains its official public library, not an undocumented search endpoint.

The response parser accepts only a JSON array within both limits. Rows without explicit provider-reported public/active status, or with malformed IDs, are omitted. Ambiguous duplicate IDs fail closed. Only bounded repository ID, reported Git revision, pipeline tag and gating status survive projection. Missing optional values remain unknown. A bounded page is never represented as exhaustive; order or popularity must not be used as evidence. These hints do not authorize any model download or execution and do not establish content identity, quality, licence, runtime suitability or local compatibility. Five synthetic regression tests exercise the boundaries.

The current dependency locks contain no TLS backend. This slice deliberately adds no dependency, network transport, Tauri IPC or renderer network permission. Before wiring a native transport, review and generate both dependency locks with the actual Rust toolchain, require HTTPS and ordinary certificate/hostname validation, disable redirects, proxies, authentication, cookies and referer, use finite connect/read/total deadlines and bounded streaming reads, reject unexpected response status/content type and test failures against local fixtures. Never automatically retry or follow next-page links. A fresh explicit user action is required for each request; document that the remote service necessarily observes the request and network address. No collective service or research transmission is authorized by this slice.

Official documentation:
- Hugging Face. (n.d.). Hub API endpoints. https://huggingface.co/docs/hub/api
- Hugging Face. (n.d.). HfApi client: list_models. https://huggingface.co/docs/huggingface_hub/en/package_reference/hf_api
- Ollama. (n.d.). Model library. https://ollama.com/library

The wire request syntax and live TLS behavior still need verification in a reviewed transport slice. No live request, compiled test result, model acquisition or physical test is claimed by this document.
