# Orbitaal TUI acceptance record — review gates

The project owner authorized this adaptation of the upstream Orbitaal v2 / ds-1.1 design proposal. The upstream design repository is unchanged. Review the current PR head and corresponding CI artifact rather than an earlier screenshot.

| Area | Verification route |
|---|---|
| Original brand | Pinned byte-identical reference raster; canonical reconstruction sampled for cell fallback; visual review of startup, home and About |
| Navigation and configuration | Textual Pilot tests; synthetic model/engine selection, custom 2-day request, explicit typed authorization and cancel |
| Engine bridge | Actual engine plan-only worker; test-only topology fixture; controlled EOF interruption; no physical inference in CI |
| Existing safety | Full existing software suite; independent watchdog and isolation paths unchanged by presentation |
| Long-duration compatibility | Disposable CI merge with independent persistent-engine PR revision `6790bef4545a74ad9beeb0b0873d8c1fbf543c86`; no remote branch changed |
| Live workspace | Same projection for actual owned snapshots and explicitly labelled synthetic replay |
| Scientific results | Read-only transactions, same-session engine selection, negative and unexecuted diagnostics, no cross-session reranking |
| Accessibility | Three themes, compact density, neutral surfaces, ASCII, reduced/off, reset/undo; finite startup/selection |
| Responsive terminal | Actual cell renders at four requested sizes; real POSIX PTY resize and terminal-restoration regression |
| Performance | Synthetic publisher and snapshot write/read CPU cost, bounded retained preview, idle, active and navigation rendering |

## Acceptance limits

The source SVG `BaryonOS-logo.svg` in the project owner's local checkout was not available to the execution environment. The exact upstream original reference raster is included; the refined lockup is retained separately. The owner should compare the local SVG before final brand acceptance.

The Kitty-protocol raster path is checked in CI only as the exact byte stream on a pseudo-terminal; display in a real Kitty-protocol emulator, terminal color-capability matrix, actual GPU/cgroup inference session, paired physical benchmark overhead and multi-day physical soak require an appropriate authorized local environment. A synthetic PTY lifecycle test does not establish real-system watchdog cleanup, and a fixture is not research evidence. The owner still determines final visual acceptance.

The application currently implements finite convergence and selection motion, not every upstream desktop animation verbatim. Accessibility roles with no direct terminal analogue (font face/size, transparency, native target geometry) are terminal adaptations rather than claims of desktop equivalence. Exact learned causal parameter interactions are not invented: recorded coverage, heuristics and interaction-category observations remain inspectable.

No empirical measurement or publication claim is created by these tests. No merge is justified solely by an authored test or planned artifact; use the actual results.
