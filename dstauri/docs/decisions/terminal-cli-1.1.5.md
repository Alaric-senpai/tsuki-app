# Decision: ship a standalone `tsuki-cli` TUI with 1.1.5

**Status:** Implemented in 1.1.5  
**Date:** 2026-12-01

## Context

The desktop app is resource-heavy to launch during source and queue testing, and the user also develops in Termux, where GTK/WebKit builds are unavailable. A terminal interface should exercise real app behavior—not a second, reduced implementation—with the existing SQLite catalog, config, sources, yt-dlp queue, and event semantics.

## Decision

Split the Rust application into a Cargo workspace:

- `tsuki-core`: Tauri-free config, SQLite, source clients, downloader queue, events seam, and shared actions. It is the only implementation of app behavior.
- the existing `tsuki` package: Tauri desktop shell and thin IPC adapters; it re-exports core modules to preserve existing `crate::…` references.
- `tsuki-cli`: ratatui + crossterm interface linked to `tsuki-core`, with no GTK, WebKit, or Tauri dependency.

The CLI uses the same platform config/data directories by default (`com.alaricsenpai.tsuki`), with environment/flag overrides for isolated development. It provides Library, Series, DonghuaStream Explore, Downloads, Settings, and Console screens. Tauri and terminal queue events implement the shared `DownloadEvents` seam.

The desktop bundle includes `tsuki-cli` as a target-triple-suffixed external binary. `bun run cli` provides a direct development path; `bun run cli-sidecar` builds the packaged binary.

## Options considered

1. **Keep logic in the Tauri crate and launch the desktop app for testing.** Rejected: CLI would link desktop dependencies and would not run on Termux.
2. **Build a separate CLI implementation of DB/source/downloader behavior.** Rejected: duplicated semantics would drift and would not adequately test the app.
3. **Extract `tsuki-core` and share it from both front ends.** Chosen: slightly larger initial refactor, but one source of truth for data, network, and queue behavior.

## Consequences

- Core dependencies must remain Tauri/UI-free; only host adapters emit UI events or notifications.
- SQLite migrations live in `src-tauri/crates/tsuki-core/migrations/`.
- Both clients use the same local config and database unless their explicit overrides point elsewhere.
- Explore in the first CLI release is DonghuaStream-only; source parsing fixes are shared with the desktop app.
- Packaging must build a CLI binary for each target triple before Tauri bundles it.

## Keyboard map

- `1`–`6` select Library, Series, Explore, Downloads, Settings, Console; Tab/Shift-Tab cycle.
- `↑`/`↓`, PageUp/PageDown, Home/End navigate lists; Space marks rows where applicable.
- Library: `m` create a local series, `a` Explore, `s` sync archives, `u` check updates, `d` delete with confirmation.
- Series: `i` add an episode page URL, `d` queue selection, `a` select all, `n` clear selection, `r` retry selected, `p` resolve selected source URL.
- Explore: `/` search, `n`/`p` paginate, `o` cycle sort, `g/s/t/y/u/v` cycle genre/status/type/season/studio/subtitle filters, `f` accepts a raw `field=value`; Enter opens a series, `a` imports, `d` imports and queues downloads; `e` appends to a library series, `E` appends and queues downloads.
- Downloads: Space pause/resume queue, `p`/`r` pause/resume selected, `c` cancel, `x` remove, `[`/`]` reorder, `C` clear finished, `u` unqueue all, `X` cancel all, `+`/`-` change concurrency, `y` update yt-dlp, `l` logs.
- Settings: Enter edit a known setting. `?` opens help; Esc backs out; `q` or Ctrl-C exits.
