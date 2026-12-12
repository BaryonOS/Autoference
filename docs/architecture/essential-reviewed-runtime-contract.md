# R01.1 — reviewed native reference runtime contract

Status: first software-only source slice; no native inference launch, physical compatibility or production approval.

The reference runtime pin is the exact upstream llama.cpp revision aace1f59402c58ada651eb08b736b2edaac597d0 documented in runtime-evidence-v015.md and gguf.py. The independent Python adapter and its discovery, scientific projection, safety and quality semantics remain unchanged. A trusted local reviewed manifest must additionally supply the exact raw SHA-256 of an approved binary and selected flag/value evidence. No official binary digest, trusted distribution/signature verification, runtime probe or process launch is supplied here. Fixtures use ordinary synthetic bytes, not a runtime executable. No inference is enabled from PATH or loopback inventory.

The Rust adapter uses the existing file-identity contract to hash the exact open regular file under a byte budget, cooperative deadline and cancellation. The raw artifact digest is the single shard digest, not the model aggregate identity. Rechecks use the same open handle plus ordinary-mutation stamps; they cannot authenticate a manifest, guarantee immutable bytes, protect an executable reopened by path, prove dependency integrity or replace guarded launch. A wrong revision, digest, unknown/duplicate selected flag, missing required declaration or unsupported value fails closed. Unknown options in upstream help are not automatically usable and are not treated as selected options.

The current projection is intentionally narrow: CPU-only, fixed 524,288-token context, explicit single slot, Q8_0 or a separately declared F16 KV protocol, no GPU/KV/op offload, no context shift or repack, explicit mmap, fit off, precision-specific Flash Attention, speculative none, zero cache RAM/checkpoints and evidence verbosity 4. Typed thread/batch values are bounded by trusted local planning limits. The selected flags use explicit allowlisted aliases; this is not a complete help parser or source-level proof of all actual option values. The model path, port and authentication key are deliberately absent. CPU-only is a development reference, not a permanent scientific exclusion or a guarantee of safe memory use. Other configurations remain future reviewed candidates.

The Q8_0 plan requires explicit reviewed support for Flash Attention on.
The earlier CPU projection forced it off, contrary to the Q8_0 rule in
[catalog.space](../../catalog.py) and the [collective empirical validator](../../native/contracts/src/collective_empirical.rs).
The existing constructor can only establish the F16 reference with explicit
off support. The additional constructor requires separate evidence for on.
Flag presence alone is insufficient. Neither constructor can substitute one
precision for another. These manifest assertions do not prove execution.

The plan consumes the existing M-owned AuthorizedLocalSelection and retains the observed runtime handle until inspection is complete. It uses the existing GGUF observation and ordered model identity; reported model context must be at least the reference context. No runtime capacity, supported architecture, scientific quality, actual occupancy, resource reserve, qualification or execution admission follows. The model observation consumes handles and is not an immutable executable model snapshot. R01.2 must coordinate with M for fresh verified immutable ownership and with R02 for independent admission, owned process and loopback lifecycle, without trusting user-supplied paths or renderer metadata.

Tests are authored for version, malformed hash, unknown and duplicate flags, missing required capabilities, bounds, precision, same-length executable substitution, ordinary mutation, byte/cancel limits and invalid authorized model selection. No actual model/runtime or physical test. The toolchain was unavailable locally; exact-head protected CI and review are outstanding. No new dependencies, shared register edits, persistent device identifiers, network or third-party OS-wide policy.
