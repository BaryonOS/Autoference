# ADR-008 — Runtime launch readiness: owned loopback listener, environment key, closed environment

- **Date:** 2026-12-17.
- **Status:** Accepted by the integration owner as the software design (2026-12-17); not a project-owner decision. No implementation exists. llama-server facts are unverified at the pinned revision until physical evidence exists.
- **Scope:** R03.2 gated launch, R02.2 owned leaf, O03.1 guarded measurement stream.

## Context

The runtime arrives as an already-open handle from the authorized selection (`native/core/src/discovery/custom.rs:1-2`; `docs/architecture/essential-reviewed-runtime-contract.md:19`) and is gated through the launcher (`native/core/src/supervision/launch.rs:33-35`). R03.2 releases the gate only after attachment to the prepared leaf (`native/storage/src/runtime_journal/controlled/linux.rs:130-139`). The launcher then executes the handle in place, so the runtime keeps the supervisor's direct child PID (`launch.rs:4-5`), with a cleared environment and exactly the given arguments (`launch.rs:43-44`, `:70`). Stdin is the gate; bytes after the start frame are discarded (`launch.rs:6-7`, `:51`). The launcher cannot close inherited descriptors above 2, so the supervisor must spawn it with a clean table (`launch.rs:12-13`); no channel for extra descriptors exists.

The reviewed pin is llama.cpp `aace1f5` (`native/core/src/runtime.rs:17`). Its manifest requires `--host`, `--port` and `--api-key` (`runtime.rs:26-31`). The plan fixes `--host 127.0.0.1` and `--device none` (`runtime.rs:229`, `:236`) and omits the model path, port and key (`runtime.rs:487`; contract `:9`).

The readiness frames are fixture-only, not production authentication (`native/core/src/runtime/readiness.rs:1-4`). The fixture child binds port 0, reports it over a private pipe and proves itself first (`native/core/tests/runtime_launch_fixture.rs:152-171`, `:327-333`); a real llama-server does neither. The handover carries an environment allow-list, the key off argv, and shard handles into gate wiring (`docs/development/essential-handover.md:36-39`).

The Python engine puts the key on argv (`adapter.py:119`), rebinds a closed free port (`adapter.py:150-151`) and accepts `/health` alone (`adapter.py:246-247`). It stays unchanged (AGENTS.md rule 11).

## Decision

1. **Port and bind.** The host is `127.0.0.1` only; `--reuse-port` and Unix sockets are never used. Autoference draws a candidate port uniformly from 49152–65535 with OS randomness. It never binds, closes and rebinds; the choice is not a reservation. The choose-bind race is closed by identity, not prevention. The Linux adapter accepts port P only if exactly one listening TCP socket on P exists across `/proc/net/tcp` and `/proc/net/tcp6`, bound to 127.0.0.1, and its inode appears in `/proc/<owned pid>/fd`. Another listener, no listener by the deadline, or child exit (for example after a bind failure) refuses the launch before anything is sent. A retry is a new launch under a new admission. If `--port 0` is verified at the pin, the port may instead be read from the same owned-socket table; runtime output is never parsed for it.
2. **Secrets.** A per-run key is 32 bytes of OS randomness, hex-encoded, held only in memory, and never logged, persisted or sent to the renderer. It reaches the runtime as `LLAMA_API_KEY`, set by the launcher after clearing the environment. The alternatives fail: stdin is the gate; no descriptor channel exists (the same gap blocks shard handles, see Open); argv is readable by other users through `/proc/<pid>/cmdline`; `--api-key-file` is not in the reviewed manifest and leaves a secret on disk after a crash. `/proc/<pid>/environ` is readable by the same user, as a 0600 file would be; the gain over argv is cross-user confidentiality. Environment blocks exist on all target platforms. The reviewed manifest must also record the `LLAMA_API_KEY` alias of `--api-key`; without it the launch is refused. Decision 4 proves the key took effect.
3. **Environment allow-list.** The supervisor spawns the launcher with a cleared environment and sets only listed names. `run_launcher` keeps `env_clear()` and copies only those names from its own environment. For the current CPU-only projection the closed list is `LLAMA_API_KEY` (per run) plus the constants `LANG=C` and `LC_ALL=C`. The Python launch environment also sets `HOME` and `PATH` (`exec_checked.py:21`); this list drops both. `LD_*` and `LLAMA_ARG_*` are excluded; llama.cpp reads option aliases from `LLAMA_ARG_*`. `HIP_VISIBLE_DEVICES`, `ROCR_VISIBLE_DEVICES`, `GGML_VK_VISIBLE_DEVICES` and `CUDA_VISIBLE_DEVICES` are candidates only, each admitted with the reviewed GPU projection that needs it. No Metal variable is identified. Values are supervisor-produced, never copied from the user's session. `HIP_PATH` and `ROCM_PATH` remain discovery inputs (`native/core/src/discovery/rocm.rs:249`). Extending the list requires an amendment to this ADR, an entry in one core constant, and a negative test in which the runtime role finds exactly the listed names.
4. **Readiness proof.** Ready means, in order and before the guard deadline: (a) the owned child has not exited; (b) the owned-listener check passes; (c) `GET /health` returns 200, while 503 (loading) is polled again; (d) an unauthenticated `GET /props` returns 401, proving the key is active; (e) `GET /props` with `Authorization: Bearer <key>` returns 200; (f) (a) and (b) repeat. Only then does the controller report running. `/health` alone is insufficient because it is public. The key is never sent before (b), applying `readiness.rs:64-65` to the key. The frames stay fixture-only; the loopback-only, non-zero-port endpoint construction (`readiness.rs:57-61`) gains a constructor from an owned-listener observation. Child-exit checks follow fixture `:323` and `:334`.
5. **Request transport.** `std::net::TcpStream` with HTTP/1.1, `Connection: close`, one request per connection, and fixed paths: `/health`, `/props`, and the completion endpoint of the R03.1 codec (`native/core/src/runtime/stream.rs:1-5`). Each read has a timeout no longer than the guard poll interval, as `run_guarded_stream` requires (branch `codex/o03-1-guarded-stream-loop`, `native/core/src/inference_measurement.rs:211-213`). Core has no HTTP dependency (`native/core/Cargo.toml:8-17`). The cost is a bounded status and header parser, redirect refusal, and a bounded chunked decoder if streams are chunked.
6. **Platform scope.** Linux first. The portable core holds the allow-list, readiness sequence, transport and endpoint type. Per-OS adapters hold randomness (Linux `rustix` `getrandom`, as in `native/core/src/supervision/linux_limits/scope/prepare.rs:101`; `rustix` is Linux-only, `Cargo.toml:16-17`), the gated launch (`launch.rs:1`) and the owned-listener observation. Windows and macOS later add only these adapters; their randomness source is open. With no Unix-socket path, all platforms share one transport. A platform refuses until its adapter is verified, with its own architecture evidence (`essential-handover.md:872`).
7. **Physical tests.** These stay last, under renewed owner authorization (`essential-handover.md:43`). One real `llama-server` run at `aace1f5` confirms: the `LLAMA_API_KEY` alias; `/props` 401/200; `/health` 503 then 200; startup with only the closed environment; collision refusal on an occupied port; the stream encoding; and termination of the owned process only, with leaf cleanup. The owned-listener check itself is tested in CI against the fake fixture (AGENTS.md rule 7).

## Launcher-role requirement

Affinity mode lists the launcher's threads, then sets each affinity (`pin_threads`, `prepare.rs:302` on PR #348 branch `codex/r02-2-placement-modes`). A non-leader thread that exits in between can have its tid reused by a foreign same-user thread, which is then pinned; the relist refuses but does not undo the pin. The gated launcher must therefore stay single-threaded until its start frame is released, spawning nothing before exec. Attachment may then require `thread_ids(pid) == {pid}`, closing the window. Enforcement in code is open for the launcher-role slice.

## Consequences

- `run_launcher` gains a closed environment pass-through; the supervisor's launcher spawn clears its environment.
- `RuntimePin` records the `--api-key` environment alias. Launch arguments gain `--port` and nothing secret.
- Core gains a Linux owned-listener adapter and a minimal loopback HTTP client, with no new dependency.
- A runtime that ignores the key, binds elsewhere, shares its port or exits is refused before any secret or prompt is sent.
- The native path differs from the Python engine on key channel, port choice, readiness and environment; parity checks must treat the environment as a controlled variable.
- **Open:** model shard handles beyond the three stdio slots (`essential-handover.md:39`). The model path on argv is visible to other users.

## Rejected alternatives

- **Unix socket with SO_PEERCRED:** contradicts the fixed `--host 127.0.0.1` plan, is unverified at the pin, and needs a second transport elsewhere.
- **Pre-bound listener handed over:** no socket inheritance confirmed; no descriptor channel.
- **Bind, close, rebind (Python):** leaves the race open.
- **Nonce echo frames:** llama-server cannot speak first.
- **`/health` 200 as proof:** public.
- **Key on argv, in a file, or on the gate:** see decision 2.
- **`reqwest`:** only in `native/models` (`native/models/Cargo.toml:13`); brings native-tls and proxy handling into core and does not fit the per-read guard loop.

## Unverified facts

- **In current upstream llama.cpp documentation, not checked at `aace1f5`:** the `LLAMA_API_KEY` alias; `--api-key-file`; Unix-socket `--host`; `--reuse-port`; `/health` public, 503 while loading, 200 when ready; `/props` keyed, 401 without key; `LLAMA_ARG_*` aliases.
- **Not confirmed in any primary source:** `--port 0` acceptance; chunked streaming; startup without `HOME` or `PATH`; the GPU variable names; the `/proc/net/tcp` inode to `/proc/<pid>/fd` mapping as an ownership proof.
