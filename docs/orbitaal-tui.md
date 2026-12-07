# Orbitaal TUI — interactive review slice

This opt-in application runs from a checkout. It is not yet a replacement for the guarded execution CLI, nor evidence of physical inference or owner visual acceptance.

## Install deliberately

Textual 8.2.8 is pinned for the optional application; Rich 14.2–14.x is compatible with its declared dependency family. Textual is preferred here for keyboard navigation, focus, layout, resizing, themes and headless cell-render tests. Its actual runtime cost must be measured, not assumed negligible. This dependency is not part of the existing installation or startup. No application code installs it.

In an existing virtual environment, from the checkout:

```sh
python -m pip install -r requirements-orbitaal.txt
python -m orbitaal_tui --demo
python -m orbitaal_tui --db ~/ai/autotuner-results/experiments.sqlite3
python -m orbitaal_tui --plain
```

The standard-library listing also applies to non-interactive terminals. Existing autotune commands and automation are unchanged. The shared package configuration is deliberately left alone while the persistent research branch changes it. Package/entrypoint integration is a later review gate.

## Controls

Arrow keys and Enter navigate the menu and records; Tab changes focus. Ctrl+Shift+P opens the command palette where the terminal distinguishes that combination, with Ctrl+P as the terminal-safe fallback. Slash commands are entered in the palette. F1 opens documentation; Ctrl+Q exits the read-only application. Enter submits a record filter; Prev/Next page the stored records; Sort toggles chronological order. Select a record to inspect a bounded preview. Settings provide three themes, compact density, neutral material, ASCII status marks and reset; preferences are session-local and motion is disabled.

Available commands include /status, /experiments, /results, /knowledge, /hardware, /settings, /help, /about and /exit. /start, /resume, /models and /stop are explicitly unavailable in this slice. The existing CLI remains responsible for model selection, live admission, explicit authorization, physical execution, deadlines, cancellation, watchdog and cleanup.

## Research and evidence boundaries

The database browser uses the actual local SQLite records through the read-only adapter, including interrupted, unsafe and incomplete rows. It never interprets execution success as scientific qualification. Research results show recorded final-phase experiments; there is no invented ranking, Pareto analysis, qualification or compatibility inference. Knowledge exposes stored session signatures, not an implemented learning engine. Hardware is a read-only point-in-time sample, not a session peak or safety verdict. The real dashboard says that no live transport is connected.

Demo mode creates an isolated temporary synthetic database and a labelled replay frame. It never reads or writes real research records. Synthetic states cover active, validation, complete, incomplete, unsafe and interrupted presentations. The dashboard's budget fraction is distinct from research coverage. All example metrics are fictional; no predecessor scores are imported.

See the [foundation](orbitaal-tui-foundation.md) for source provenance, theme and record boundaries, and the [brand notice](../orbitaal_tui/brand/NOTICE.md) for the unresolved original source logo. Actual graphical terminal image protocols, derived original logo cells, motion/convergence, persistent accessibility settings, structured authorization, full live event transport, command-based cancellation, independent validation details, learned interactions and Pareto inspection remain acceptance gaps. No core research file or BaryonOS OS repository is changed.

## Software verification

```sh
python -m unittest discover -s tests -p 'test_orbitaal*.py' -v
python tools/render_orbitaal.py /tmp/orbitaal-screens
python tools/measure_orbitaal_overhead.py
```

The dedicated CI workflow installs the optional dependencies in its isolated test environment, runs interaction tests and exports actual Textual-rendered SVG cell screens at 80×24, 120×40, 160×50 and 240×60. These are synthetic headless cell renders, not screenshots captured from a physical terminal emulator and not proof of terminal restoration, image protocols or real hardware. The synthetic timing tool measures process CPU during event projection, idle and repeated route rendering, not paired inference overhead. Review the actual CI run and artifacts; this documentation does not assert that they passed.
