# Tsuki (Tauri app)

This directory contains the Tauri v2 + Rust + Next.js rewrite of Donghua Stream.
See the [root README](../README.md) for installation, configuration, build
instructions, and the project disclaimer.

Quick start:

```bash
bun install --frozen-lockfile
bun run sidecars
bun run tauri dev
```

Run the terminal client without GTK/WebKit for source and queue testing (also
works on Termux where a native Tauri build is unavailable). Downloading still
requires yt-dlp and ffmpeg from PATH or the shared app-data bin directory:

```bash
bun run cli
```

The desktop build packages `tsuki-cli` beside the app as a target-specific
sidecar. For a standalone release binary, run `bun run cli-sidecar`.

Quality gates:

```bash
bun run typecheck && bun run lint && bun run test && bun run build
cd src-tauri && cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test
```

The desktop UI is a static Next.js export. Filesystem, network, database, and
process work lives in `tsuki-core`; the desktop calls it through Rust commands,
and the terminal client links it directly. Add shadcn components with
`bunx shadcn@latest` — do not hand-edit `components/ui/`.
