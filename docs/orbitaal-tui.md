# Orbitaal TUI — BaryonOS Autoference

Orbitaal TUI is the optional, interactive terminal workspace for the existing Autoference engine. It does not replace the research algorithm, independent watchdog, memory admission, isolation, provenance checks, or headless CLI. It runs from a checkout during the staged integration with the persistent-session engine.

## Deliberate installation

Textual 8.2.8 and Rich 14.x are explicit optional dependencies, chosen for focus, navigation, responsive layout, and testable cell rendering. No application code installs software or model weights. From a checkout and an existing virtual environment:

```sh
python -m pip install -r requirements-orbitaal.txt
python -m orbitaal_tui --demo --graphics cells
python -m orbitaal_tui --db ~/ai/autotuner-results/experiments.sqlite3
python -m orbitaal_tui --plain
```

## Temporary status

By owner decision of 2026-12-22 this interface is a temporary technical interface, not the product design, and its visual design is not refined further. The project's design workstream owns the complete Autoference interface design, including the Rust-native terminal interface that replaces this one ([#391](https://github.com/BaryonOS/Autoference/issues/391)). Removing the image libraries left five temporary technical limitations, which that issue resolves or retires by a recorded design decision:

1. Sixel is not available: a terminal with Sixel but without the Kitty graphics protocol does not get the raster.
2. A terminal without a graphics protocol shows the derived cell mark instead of the former colored half-block rendering of the raster.
3. The raster needs a 24-bit color announcement in `COLORTERM`; without it, for example in a remote session that does not forward the variable, the cells are kept.
4. Platforms without `termios` keep the cells, because the capability question needs it.
5. Inside tmux or screen the question is not asked and the cells are kept.

No graphics path of this interface has been seen in an actual terminal emulator; the checks are byte streams on a pseudo-terminal.

## Terminal graphics

Terminal graphics need no image library. With `--graphics auto` on a terminal that announces 24-bit color, the application asks the terminal before the interface starts whether it accepts the Kitty graphics protocol with Unicode placeholders. It sends the packaged prepared raster of the original reference artwork only when the terminal confirms that feature, or identifies itself as Kitty and accepts the protocol; the terminal decodes and scales the raster, and the application only prints placeholder text. A terminal that does not answer keeps the cells. Inside tmux or screen the question is not asked and the cells are kept. Every other terminal, monochrome preferences and redirected output keep the original-derived cell mark. Sixel is not implemented. The original reference raster and derivative provenance are documented in the [brand notice](../orbitaal_tui/brand/NOTICE.md).

`--theme dark|light|contrast`, `--motion full|reduced|off`, `--ascii`, and `--graphics auto|cells|off` provide explicit presentation overrides. Dumb or redirected terminals use the standard-library read-only listing. The existing `autotune.py` CLI and dependency-free execution remain available. Package/entrypoint integration is deferred until the shared persistent-session package configuration is integrated.

## Controls and workflow

Arrow keys and Enter navigate options, Tab moves focus, Ctrl+Shift+P opens the command palette where the terminal distinguishes that combination, with Ctrl+P as the terminal-safe fallback. Enter submits a record filter. Prev/Next page the database, Sort changes chronology, and the result section controls page engine-reported arrays.

| Command | Function |
|---|---|
| /start, /models | Local runtime/model discovery and structured selection |
| /resume | Explicit resume request and stored candidate sources |
| /status | Owned worker's observed session workspace |
| /hardware | Device inventory or the current observed sample |
| /experiments | Stored attempts, including negative and unsafe outcomes |
| /results | Session report sections, Pareto fronts, qualification and not-run decisions |
| /knowledge | Local sessions, campaigns and durable checkpoints |
| /events | Bounded independently navigable event inspector |
| /settings | Theme, density, neutral material, ASCII and motion; reset/undo |
| /methodology, /help, /about | Local documentation and provenance |
| /stop, Ctrl+C | Controlled stop of the owned child only |
| /exit, Ctrl+Q | Exit, or confirm stop and wait for worker return |

Select engine/model explicitly or enter exact local paths. Inspect the protocol, context, KV precision, authorized duration (minutes/hours/days), optional absolute cutoff, optimizer, CPU-only choice, extra reserve, seed and output location. Named resume sources are candidates only; actual measurement compatibility is decided by the engine. A blank Resume source explicitly requests all compatible local observations, never predecessor scores. Unsupported modes are marked unavailable on the older engine; the UI has no independent 45-minute cap.

Inspection launches the engine's existing `plan-only` mode without inference, stores the original report in a private guided-plan directory and checks its exact request identity. A successful static plan is required, the named primary reference is retained, and the user must type AUTHORIZE in an ordinary application dialog before a physical worker starts. The actual engine rechecks the budget, model/runtime identity, live admission, cgroup and independent watchdog. The application does not impersonate a trusted Kern surface.

## Architecture and safety

The versioned snapshot bridge is enabled only inside the separately owned CLI child. It uses the existing Dashboard reducer and observed runtime evidence; a renderer thread publishes one coalesced private atomic snapshot every three seconds, plus the final frame. The parent polls at most twice per second and updates only on a changed frame or freshness state. Snapshots are capped at 256 KiB, event history at 64 entries, and the stdout preview at 64 short entries. No extra inference endpoints are queried. The distinct `orbitaal` presentation profile is recorded in the existing manifest and signature; timing compatibility is not inferred across profiles.

The child is launched using an argv list with no shell. Closing its private control pipe requests interruption in that child; it never sends signals to external servers, process groups or unrelated processes. Parent loss closes the pipe. Stop-and-exit waits for the child; the independent watchdog remains authoritative. Missing final status or cleanup evidence is reported as unknown, not as success.

The result browser opens SQLite read-only and pages at 50 records. It reads engine-created manifest/selection files only for the selected committed run, validates provenance, and bounds the preview; it never overwrites or reranks raw records. Qualification, same-session Pareto fronts, reference comparisons, unexecuted scheduling decisions, and observed coverage are the engine's own results. Missing validation is never passed. Oversized previews remain in their original files. No telemetry leaves the machine.

The terminal brand uses the original reference artwork where a supported graphics backend is available; derived cells sample the canonical original-mark reconstruction's paths and circles. The 1,400 ms finite convergence and 160 ms selection transition are nonblocking; reduced/off are static and decorative research loops are disabled. The other upstream timing roles remain available in the token contract; the terminal implementation does not claim native OS pixel/animation equivalence. Preferences are stored locally under XDG_CONFIG_HOME (or ~/.config), independent of scientific parameters. Demo mode uses a temporary synthetic database and reports and does not persist preferences or execute research.

See the [foundation](orbitaal-tui-foundation.md) and [acceptance record](orbitaal-acceptance.md).

## Verification

```sh
python -m unittest discover -s tests -p 'test_orbitaal*.py' -v
python tools/render_orbitaal.py /tmp/orbitaal-screens
python tools/measure_orbitaal_overhead.py
```

The CI workflow runs the existing software regressions and dedicated synthetic interaction, authorization, read-only record, engine-plan, control-pipe and POSIX PTY tests. It renders actual Textual cells at 80×24, 120×40, 160×50 and 240×60. A separate disposable checkout verifies the pinned persistent-engine revision without modifying that PR. Results and artifacts belong to the exact CI commit; a green software run is not proof of physical model execution, zero inference overhead, graphical-protocol compatibility on every emulator, or a multi-day physical soak.
