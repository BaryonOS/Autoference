# M04.2 — Pinned artifact HTTP policy and journaled transport

The Linux and macOS Rust worker consumes a [locked stage](essential-model-quarantine.md)
for one explicitly approved artifact. The native caller must obtain informed
approval of the exact pinned manifest and storage budget before acquiring a
stage. Resume requires fresh approval. The ticket supplies the public repository,
40-character revision and selected GGUF filename. Only the locked stage supplies
the observed offset. No renderer URL, path, credentials or automatic request is
accepted. The desktop has no download command yet.

The blocking client requires HTTPS and native certificate validation with at
least TLS 1.2. It disables proxies, automatic redirects, retries, compression,
cookies and referrers. Each GET requires a current journal generation and a
live check of the available space and approved reserve. The connection timeout
is at most three seconds and the blocking I/O timeout at most five seconds.
Each approved hop gets a fresh blocking client with both limits capped at
the time remaining after the storage check. Recheck cancellation and the
deadline after client construction and immediately after sending.
The overall deadline and cancellation are cooperative. They do not interrupt
a blocking OS call. A bounded pull reader feeds the journaled writer directly.
The pinned blocking client applies the timeout to each response read. A
continuous stream may therefore take longer than one read timeout. A
truncated or stalled body is a transport failure. Storage and journal
errors remain distinct from that failure.

The reviewed redirect subset is four exact Hugging Face file-content CDN hosts
(US/EU LFS and US AWS/GCP CDN), HTTPS 443 only, at most three transitions,
exact raw authority and no userinfo or fragments. The provider documents
additional Xet API hosts. Those and legacy or unknown endpoints remain excluded.
See [model download documentation](https://huggingface.co/docs/hub/models-downloading)
and the [file download API](https://huggingface.co/docs/huggingface_hub/package_reference/file_download).
Signed URLs stay in memory and never enter diagnostics or the journal.
The HTTPS sender discards the underlying client error before it can reach
the transfer callback or a test assertion. Both paths use the same sender.
Only the isolated test can substitute a loopback URL on a copy of the policy.

A fresh request accepts only 200. Resume requires 206 with the exact canonical
range and total. Require the exact remaining Content-Length, accepted MIME,
identity encoding and a matching revision if reported. Reject duplicate or
contradictory framing. The stage independently reads back the complete file
and verifies the expected SHA-256 before marking it verified. An interrupted,
uncheckpointed tail requires explicit recovery. A verified artifact stays in
quarantine and grants no installation or execution authority.

Run `python3 tools/essential_catalogue_tls_fixture.py` for local TLS coverage.
The test replaces the destination only inside its loopback harness and uses a
temporary CA. The Unix branch exercises the real lock, SQLite journal, short
body, tail recovery, cancellation, incorrect ranges, denied and approved
redirects and readback with synthetic bytes. The two-byte checkpoint interval
exists only in tests. Provider compatibility and an approved small public
model transfer outside routine CI remain unverified.
