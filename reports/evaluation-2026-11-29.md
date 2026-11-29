# Donghua Stream / Tsuki — codebase evaluation (2026-11-29)

Scope: whole repository at `/home/alaricsenpai/Documents/projects/ytdl` (legacy Python app at the repository root, Tauri v2 app in `dstauri/`). No code changes were requested or made; this document is the deliverable.

Ground rule: findings below are either **verified** (source read and/or network probe performed, with file:line given) or explicitly marked **unverified**. Semgrep output was triaged rather than copied.

---

## 1. Executive summary

The migration is broadly functional, but four problem areas are real and material:

1. **Two auto-update paths can execute or write attacker-controlled content.** The `yt-dlp` self-updater fetches an unsigned binary from a moving `latest` URL, installs it into the path that `YtDlp::locate()` prefers, and only then runs `--version`. The app updater writes a release-JSON-supplied filename into the updates folder with `Path::join`, so `../` or an absolute name escapes the directory; installers are not verified either. Both are reachable with automatic behaviour enabled by default.
2. **The Tauri webview boundary is much looser than the project's own spec.** The asset protocol scopes `$HOME/**`, the CSP allows `unsafe-inline`, wildcard HTTPS images/media/frames and a local dev-server origin, `withGlobalTauri` is on, and `opener:default` is unscoped. AGENTS.md §8 requires the asset scope to be restricted to download directories.
3. **The Streamplay "alternative resolver" does not exist and the guard is in the wrong place.** A DonghuaStream episode that resolves to a Streamplay embed bypasses the only Streamplay check, so yt-dlp receives a dead embed URL and reports a generic "Unsupported URL" after exhausting retries. The replacement worker can therefore "repair" an episode into another broken state.
4. **Crawling is half-complete and one source cannot work at all.** The `wowtpix` module points at `wowtpix.com` (dead DNS); the real site is `wowtopix.com`, and even after renaming the domain its `<article class="bs">` / `itemprop="url"` parser matches nothing on the live site. Dongsub uses double-quoted selectors against single-quoted live markup. Seven sources return no recommendations; several return empty metadata; `SourceEpisode` has no subtitle/duration/thumbnail/playable fields; pagination is real only for some sources. Six ~600-line scraper files are near-identical copies.

Bundle and dead-code issues are secondary but easy wins: ~5.8 MB of unreferenced images in `public/`, `react-player` pulling ~190 MB of node modules for one route, five unused npm packages, and six unreferenced components. The shipped binary is already size-optimised in `Cargo.toml`; the bundle story is dominated by bundled sidecars (~120 MB per platform), not by the Next.js export (13 MB).

---

## 2. Method and limitations

- **Manual review:** read Rust commands, updater, config, DB queries, sources, replacement worker, downloader queue, tauri config/capabilities, CI workflows, frontend routes/components, `next.config.mjs`, `package.json`, sidecar script, `docs/decisions/player.md`, `docs/PROGRESS.md`, and the legacy `sources.py` / `app_config.py` reference.
- **Live probes (2026-11-29):** HTTP status and selector counts for all configured source homepages; `animecube.live/api/catalog` JSON shape; three DonghuaStream episode pages. Output saved under `/tmp/opencode/crawl-probe/`.
- **Semgrep:** OSS engine 1.187.0, run-all mode, whole repo, 10 rulesets (baseline, Python, JavaScript/React/Next, Rust, GitHub Actions, YAML, Trail of Bits, elttam), every command with `--metrics=off`. Output: `/tmp/opencode/semgrep-eval_1/results/results.sarif` (24 findings). Pro was unavailable, so **cross-file taint tracking was not performed** — inter-procedural flows are manual-review-only. One ruleset failed (`p/yaml`, exit 7), one covered nothing (`p/nextjs`), and no `.semgrepignore` existed so built-in/gitignore exclusions applied (the gitignored `venv/` and `build/` were skipped). Those gaps are listed in §4.
- **Not done:** no runtime exploitation, no signed-release verification attempt, no Wayland/mpv spike, no `cargo clippy`/`cargo test`/`tsc --noEmit`/`bun run lint`/`bun run build` execution (this was an evaluation, not a change). CI passed at HEAD `cf2f2ee` per repository history, not re-run here.

---

## 3. Security review

### Severity summary

| ID | Severity | Issue | Location |
|---|---|---|---|
| S1 | **Critical** | Unsigned, unpinned `yt-dlp` self-update installed into preferred executable path → RCE | `dstauri/src-tauri/src/downloader/updater.rs:33-90`, `downloader/ytdlp.rs:488-495` |
| S2 | **High** | App installer path traversal from release JSON + no signature; auto-download on by default | `dstauri/src-tauri/src/app_updater.rs:62-90,154-195` |
| S3 | **High** | Over-broad webview boundary: `$HOME/**` asset scope, permissive CSP, `withGlobalTauri` | `dstauri/src-tauri/tauri.conf.json:14,24-45` |
| S4 | Medium | Unscoped `opener:default` capability; no production capability split | `dstauri/src-tauri/capabilities/default.json` |
| S5 | Medium | Frontend-controlled path passed to `open_path` without canonicalisation | `dstauri/src-tauri/src/commands/config.rs:42-69` |
| S6 | Medium | Legacy import executes env/PATH-selected Python script | `dstauri/src-tauri/src/commands/legacy.rs` (`find_export_script`, `pull_legacy_data` ~245) |
| S7 | Low | `format!`-built SQL (bounded integer) and two `QueryBuilder` sites to review | `dstauri/src-tauri/src/db/queries.rs:864-870`, 837, 905 |
| S8 | Info | Redirect-following fetcher, no response size cap, per-call regex compilation | `dstauri/src-tauri/src/sources/mod.rs:130-177`, `sources/donghuastream/mod.rs:81-90` |
| S9 | Info | `panic = "abort"` in release; two production-adjacent `.expect()` were false positives | `Cargo.toml`, `sources/animecube/mod.rs:108-109` |

#### S1 — Critical: `yt-dlp` self-updater is a remote-code-execution path

`update_ytdlp()` does roughly:

```rust
reqwest::get(format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{asset}"))
// redirect policy: default (follows)
// no checksum, no signature, no pinned version, no size limit
fs::write / set_permissions(0o755) / rename  →  <app_data>/bin/yt-dlp
Command::new(target).arg("--version")   // AFTER install
```

`YtDlp::locate()` / `find_binary()` checks `<app_data>/bin/<name>` **before** the bundled sidecar and before `PATH`, so whatever this updater writes is what the next download executes. `--version` running after installation is not a validation gate — it is the first execution of the untrusted binary. An attacker able to influence the release asset (compromised release, MITM with a trusted redirect target, malicious proxy) gets code execution inside the app's user context on the next download. There is also no size cap, so a hostile response can fill the disk.

`scripts/fetch-sidecars.sh` is better engineered (target-triple naming, archive validation, >100 KB size check) but also downloads `latest` without a checksum.

**Fix (P0):** pin a version; download from a fixed `releases/download/<tag>/<asset>` URL; verify SHA-256 against a checksum file fetched over the same pinned tag *and* ideally a hardcoded key/signature; enforce a size limit and a timeout; write to a temp file, validate, then atomically rename; `chmod 0755` only after validation. Consider making the updater opt-in or using only signed Tauri updates. Add a test that a bad checksum leaves the old binary untouched.

#### S2 — High: app updater path traversal and unsigned installers

`pick_asset()` (`app_updater.rs:62-90`) derives `release.asset_name` from GitHub release JSON. `download()` (~154-176) does `folder.join(&release.asset_name)`; if that string is absolute (`/tmp/x`) or contains `../`, the write escapes `<app_data>/updates`. `open()` (~181-195) checks `candidate.starts_with(data_dir.join("updates"))` lexically, which does not canonicalise symlinks — a local attacker can plant a symlink. No installer hash or signature is verified, and `auto_download_app_updates=1` by default (`lib.rs` startup check) → `download_and_open()` hands the file to the OS opener automatically.

Impact: arbitrary file write (integrity/availability) and unsigned-installer execution, with automatic triggering for a default configuration.

**Fix (P0):** reject absolute paths and any `..` component; validate `asset_name` against a strict `^[A-Za-z0-9._-]+\.(exe|msi|AppImage|deb|rpm)$`; canonicalise both the updates dir and the candidate before the containment check; verify a published SHA-256 (and ideally a code signature) before opening; keep auto-download but make auto-*open* explicit; add unit tests for `../`, absolute, and symlink cases.

#### S3 — High: webview boundary is too permissive for a desktop app

`tauri.conf.json`:
- `script-src 'self' 'unsafe-inline'`, `style-src ... 'unsafe-inline'` — any injected script/style executes.
- `img-src ... https:`, `media-src ... https: http://127.0.0.1:*`, `frame-src https:` — arbitrary remote images/media/frames; the loopback wildcard is broader than the stream proxy's per-session token model needs.
- `connect-src ... http://127.0.0.1:* https: ws://localhost:3000 http://localhost:3000` — dev-server origins shipped in production, plus arbitrary HTTPS egress from the webview (all real network I/O should be Rust-side per AGENTS §4).
- `withGlobalTauri: true` exposes `window.__TAURI__` to every script.
- `assetProtocol.scope`: `$HOME/**`, `$VIDEO/**`, `$DOWNLOADS/**`. AGENTS.md §8 explicitly requires the scope restricted to the user's download directories. Because `lib/player/adapters/html-video.ts:1,93` uses `convertFileSrc`, the webview can currently read *any* file under `$HOME` and feed it to a `<video>` element — a local-file disclosure primitive if any script injection or malicious remote content occurs.

**Fix (P1):** scope the asset protocol to the configured download directories only; allowlist exact poster/media hosts rather than `https:`; remove localhost:3000 from `connect-src`; use nonces/hashes instead of `unsafe-inline` where feasible; set `withGlobalTauri: false` and rely on `@tauri-apps/api` imports (already the pattern in `lib/ipc/client.ts`); restrict `frame-src` to `none` unless a Stitch-embedded frame is required. Validate with a runtime probe that `convertFileSrc` of a file outside download dirs is denied.

#### S4 — Medium: capabilities

`capabilities/default.json` grants `core:default`, `opener:default`, `log:default`, `dialog:default`, `notification:default` to window `main`. `opener:default` is unscoped, so any frontend code can open arbitrary paths/URLs; combined with S5 this is a usable primitive. There is no separate production capability file, and no per-plugin scope entries for log/notification. Positive: there is no `fs` or `shell` capability, which limits direct file access from the webview.

**Fix (P1):** replace `opener:default` with only `opener:allow-open-path`/`allow-open-url` and a scope restricted to the configured external player and download directories; use a `main` capability and a separate development-only capability with `windows/*.tsx` dev origin removed from production builds. Re-run `cargo tauri build` with `--config` overrides to confirm denial of out-of-scope opens.

#### S5 — Medium: external player path from frontend

`commands/config.rs:42-69` accepts `path: String` and calls `app.opener().open_path(path, None)` without canonicalisation or checking it is inside a configured download folder. The configured player command is split with `split_command()` and used as the program name — this is local config, so lower risk, but a malicious config value still selects the executable. Positive: `std::process::Command` is used with separate argv, so there is no shell injection.

**Fix (P1):** resolve the path and require it to be under a download directory; reject symlinks escaping that root; let the user configure the player via the settings UI with a fixed list of recognised binaries plus one validated custom path.

#### S6 — Medium: legacy import executes a chosen Python script

`commands/legacy.rs::find_export_script()` honours `TSUKI_LEGACY_EXPORT` / `DONGHUA_EXPORT_SCRIPT` and PATH-scans for `export_legacy.py`; `pull_legacy_data()` (~245) executes it via `python_binary()`. This is user-triggered and local, but it is an arbitrary-code-execution surface in a shipped binary that otherwise promises "no Python runtime required" (AGENTS §1). An attacker with control of a config/env value gets execution.

**Fix (P2):** drop the PATH scan, require an explicit absolute path the user picks in a native dialog, show the path before execution, and gate the command behind a settings toggle that is off by default. Document that this is a migration-only tool, not a runtime dependency.

#### S7 — Low: SQL construction

`db/queries.rs:864-870` embeds `cap` via `format!`, but `cap` is a clamped integer — not injectable. Other dynamic SQL sites (137, 223, 235, 252, 264, 279, 535, 686, 698, 722, 795, 837, 905) use `QueryBuilder` with binds. No user-controlled raw SQL injection was found. Two `QueryBuilder` sites (837, 905) should still be checked for a user-supplied `ORDER BY` expression; if present, map it through a fixed enum.

#### S8 — Info: fetcher robustness

`sources/mod.rs:130-177` — 30 s timeout and a UA are set (good), but `redirect::Policy::limited(10)` follows redirects to arbitrary hosts. A scraped `href` or an attacker-controlled source could turn this into an SSRF-like probe of the local network; reachability from frontend input was **not confirmed**. `fetch_text()` calls `ensure_online()` but has no response size cap, so a hostile server can exhaust memory. `donghuastream/mod.rs:81-90` `attribute()` compiles a new `Regex` on every lookup (CPU DoS on hostile HTML).

**Fix (P2):** cap response body (e.g. 2 MB) with an incremental read; static/lazy-compiled `LazyLock<Regex>` for attribute parsing; validate redirect targets against the source host's scheme/host allowlist; reject non-HTTP(S) schemes.

#### S9 — Info: panic posture

Release profile sets `panic = "abort"`, so any future production `unwrap()`/`expect()` hard-aborts the app. The two `.expect()` sites flagged by Trail of Bits in `sources/animecube/mod.rs:108-109` are **false positives**: `digest` is a SHA-256 digest (always 32 bytes) and the `bytes[..12]` slice is guarded by `bytes.len() < 28`. The `.expect()` calls in `commands/explore.rs:449,460` are inside `#[cfg(test)]` only. Still worth adding a clippy lint gate against new production panics.

#### Positive controls observed

- Config writes are atomic with `0600` file / `0700` dir permissions (`config.rs:364-442`).
- Release profile already has `codegen-units=1`, `lto=true`, `opt-level=3`, `panic=abort`, `strip=true`.
- No hardcoded API keys or secrets in code/workflows; the YouTube key is user-configured.
- No `fs`/`shell` capability in Tauri permissions; external commands use argv, not shell strings.
- `Cargo.toml` deps are all used (`sha1` → `media_ids.rs:86`; `sha2`/`aes-gcm`/`base64` → animecube AES decrypt; `url` widely).
- `commands/mod.rs` and `lib.rs:310-400` register a large command surface consistent with the command files; no obviously unregistered handler.
- `next.config.mjs` correctly uses `output: export` and `images.unoptimized: true`.

### Semgrep results and caveats

24 findings. After triage:

- **Actionable:** 15 `github-actions-mutable-action-tag` warnings — `.github/workflows/release.yml:46,154,160,165,168,173,197` and `.github/workflows/test.yml:29,30,33,41,65,66,69,72`. All actions are referenced by mutable tags (`actions/checkout@v5`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache@v2`, `actions/cache@v4/v5`, `actions/setup-node@v5`, `oven-sh/setup-bun@v2`, `tauri-apps/tauri-action@action-v1.0.0`). Given release publishing runs on `main` with `contents:write`, pin these to full commit SHAs with a comment naming the version, and enable Dependabot for actions.
- **Legacy-only (not shipped):** `insecure-hash-algorithm-sha1` at `gui/infrastructure/thumbnails.py:41` and `media_ids.py:51`; `dynamic-urllib-use-detected` at `sources.py:133` and `youtube_api.py:366`.
- **False positives / informational:**
  - `insecure-file-permissions` at legacy `app_config.py:104` (the `0700` directory is required by AGENTS §10).
  - TOB `rs.panic-in-function-returning-result` at `sources/animecube/mod.rs:108,109` — guarded, see S9.
  - `rust.lang.security.current-exe` at `downloader/ytdlp.rs:484` — used only to locate the bundled sidecar.
  - `rust.lang.security.insecure-hashes` at `media_ids.rs:86` — SHA-1 for stable 16-hex media IDs, not a security context. Note the *functional* risk: SHA-1 collisions could theoretically merge distinct media into one dedup key; low probability, but a migration to SHA-256 with stable IDs is worth considering.
- **Gaps:** Pro unavailable (no cross-file taint analysis); `p/yaml` failed with exit 7; `p/nextjs` covered no files; no `.semgrepignore` (gitignore governed, so `venv/` and `build/` were skipped — appropriate here). Raw output and the approved plan are in `/tmp/opencode/semgrep-eval_1/`.

Reproduce: `scripts/run-scans.sh --target /home/alaricsenpai/Documents/projects/ytdl --output-dir /tmp/opencode/semgrep-eval_1 --mode run-all --rulesets ... --jobs 4`, then `uv run --no-project <skill>/scripts/merge_sarif.py raw results/results.sarif --scans scans.json`.

---

## 4. Streamplay: why the alternative resolver "does not work"

**There is no alternative resolver implementation.** AGENTS.md §14 records Streamplay as abandoned; the research in `reports/source-fallback.md` was never shipped. The only Streamplay logic is a guard:

- `dstauri/src-tauri/src/sources/mod.rs:91-98` — `is_streamplay_url()` checks the host `play.streamplay.co.in`.
- `dstauri/src-tauri/src/sources/mod.rs:105-110` — `resolve_for_download()` returns the friendly "Streamplay.co.in downloads are pending development" error **only if the page URL passed in is itself a Streamplay URL**.

Failure chain for a DonghuaStream episode whose player is Streamplay:

1. `donghuastream/mod.rs::players()` (~200-225) iterates `["data-litespeed-src", "data-src", "src"]` and keeps the first non-empty value. A Streamplay episode yields `//play.streamplay.co.in/embed/<uuid>`.
2. `pick_direct()` (~229-244) handles Dailymotion and media-file extensions, then falls back to `players.first()` for everything else — no rejection of unsupported hosts.
3. `parse_page()` (~267-288) runs `absolute_media_url()` → `https://play.streamplay.co.in/embed/<uuid>` and returns it as a valid `ResolvedMedia`.
4. `resolve_for_download()` inspects the *DonghuaStream page URL*, not the resolved media URL, so the guard never fires.
5. `downloader/queue.rs:636-663` passes `media.url` to yt-dlp options with no re-validation. yt-dlp gets a dead embed and returns "Unsupported URL" after all retries.
6. `ytdlp.rs:545-561` has a test that encodes this failure path — the bug is effectively baked into expectations.

Secondary effects:

- `sources/replacement.rs:115-122` uses `resolve_for_download(&candidate.url).is_err()` as its "only swap in a page our resolvers can actually turn into media" gate. A DHS page resolving to a dead Streamplay embed passes that gate, so the repair worker can rewrite an episode URL into another broken state. `replacement.rs:59` excludes direct Streamplay URLs via `allowed_url`/`is_streamplay_url`, but only for the candidate URL, not the resolved media.
- `donghuastream/mod.rs::attribute()` (~81-90) only matches double-quoted attributes; a single-quoted `data-litespeed-src='...'` is missed entirely.
- `players()` has no fallback to a later mirror when the first embed is dead.
- No test covers "DHS page → Streamplay embed".

**Fix (P0/P1):** validate the *resolved* URL, not the input page, in `resolve_for_download()`. Maintain an explicit set of supported/unsupported embed hosts (Streamplay, unknown hosts) and fail early with the friendly, copyable message before queueing. Make `players()` collect *all* candidates and skip known-dead hosts, and teach `attribute()` both quote styles. Make the replacement worker's gate check the resolved media, not just the page. Add fixtures for a DHS page whose player is Streamplay and for a single-quoted attribute.

---

## 5. Sources and crawling

### 5.1 Blocking functional bugs found by live probes

| Source | Probe result | Code defect |
|---|---|---|
| **wowtopix** | `https://wowtopix.com` → 200; `https://wowtpix.com` → DNS error | Whole module named `wowtpix`: `src/sources/wowtpix/`, `SOURCE_KEY="wowtpix"`, `BASE="https://wowtpix.com"`, `is_wowtpix_host()`, fixtures `wowtpix_catalog.html`/`wowtpix_series.html`, registration in `sources/mod.rs::source_for_url` / `resolve_for_download`. **The source can never work.** |
| **wowtopix parser** | Live home has 20 `<article>` elements, **0** `class="bs"` (actual `class="post-... entry tgrid"`); post URLs are `/martial-universe-season-7-episode-1-english-subtitles/` with no `/anime/` segment | Parser expects `<article class="bs">` + `itemprop="url"` + `/anime/` URLs. Fixture is 2.4 KB with 2 fabricated `class="bs"` cards, so tests pass against fiction. Even after the domain fix, zero cards would be returned. |
| **dongsub** | Live home 816 KB, 6 `<article>`, **0** double-quoted `class="bs"` / `itemprop="url"`; real markup uses single quotes (`class='post-outer-container'`) | `dongsub/browse.rs` uses double-quoted regex selectors; `attribute()` behaviour means it will miss single-quoted attributes. Likely zero cards/episodes from live HTML. |

Live selector counts (fetched 2026-11-29):

| Host | Bytes | `<article` | `class="bs"` | `itemprop="url"` |
|---|---|---|---|---|
| animekhor.org | 106,795 | 37 | 32 | 48 |
| www.dongsub.net | 816,414 | 6 | 0 | 0 |
| lmanime.com | 367,182 | 42 | 42 | 53 |
| luciferdonghua.in | 447,259 | 59 | 51 | 76 |
| animexin.dev | 150,672 | 42 | 24 | 54 |
| donghuastream.org | 75,677 | 20 | 20 | 35 |

`animecube.live/api/catalog` returns 489 KB JSON with `success:true, data.items[]`. `play.streamplay.co.in` returns 404. DonghuaStream episode pages for `a-good-day-to-ascend-episode-1/2/10-multiple-subtitles/` do expose `data-litespeed-src="https://geo.dailymotion.com/player/x19jsm.html?video=..."`, so the Dailymotion path is healthy — the problem is specifically Streamplay-hosted episodes.

### 5.2 Data model is thinner than the legacy app

`src-tauri/src/sources/browse.rs`:

- `SourceEpisode` has only `url`, `title`, `episode_number`, `number_text`, `date` — no subtitles, duration, thumbnail, or playable URL.
- `SourceSeries` has 19 fields; `CatalogPage` has `page`, `has_more`, `cards`, `total`, `cached`, `age_seconds`, `fetched_at`.
- Legacy `sources.py` produces richer detail dicts (year, duration as int, recommendations, episodes with season data). The port dropped those fields, which is why the "only half the data needed is fetched" symptom appears in the UI.

**Fix (P1):** extend `SourceEpisode` with the fields the UI actually renders (subtitle languages, duration, thumbnail, resolved-audio/subtitle hints), and populate them from the detail page where available. Keep the model in one place (`browse.rs`) rather than per-source structs.

### 5.3 Recommendations and metadata are missing on most sources

`recommendations` is populated only in `donghuastream/browse.rs:504` and `animecube/mod.rs:542`. It is explicitly `Vec::new()` in: `animekhor:346`, `animecube_live:423`, `animexin:355`, `dongsub:348`, `lmanime:326`, `luciferdonghua:355`, `wowtpix:355`.

Metadata gaps:
- `dongsub/browse.rs:340-348`: studio, network, released, duration, season empty; `genres` empty; `episode_count: 0`; `parse_series_cards()` sets `thumbnail: String::new()` (line 153).
- `animecube_live:416-419`: network, released, duration, season empty.
- `animekhor:342`, `lmanime:322`: season empty.
- `donghuastream`, `wowtpix`, `luciferdonghua`, `animexin` fill all fields.

**Fix (P1):** make a shared "detail page" parser fill the common metadata block, then let each source override only its site-specific selectors; add a conformance test asserting no field is silently empty for a fixture that actually contains it.

### 5.4 Pagination is inconsistent

- `donghuastream/browse.rs::catalog_url()` (~538-560) handles real `?page=N` for catalog and `/pagg/{n}/?s=` for search, with a tested `has_next_page()` (~574-582) and empty-page error. This is the good reference.
- `dongsub::catalog_url()` (~394-409) ignores page for the plain catalog (`/p/az-list.html` regardless of page) and uses `page_slice()` (~419) to slice already-fetched results — fetch once, paginate in memory. With a truncated source response, later pages are empty.
- `animecube_live::catalog()` (~493-534) slices a single JSON catalog (489 KB, ~finite items).
- The six newer sources use `/page/{n}/?s=` and `/genres/{g}/page/{n}/`.

**Fix (P1):** unify `CatalogQuery` handling so every source fetches page N from the site (or declares `local_pagination: true` explicitly); add a test that page 2 returns different cards than page 1 for each source using recorded fixtures.

### 5.5 Copy-paste duplication and silent degradation

Six ~596-683-line `browse.rs` files (`animekhor`, `dongsub`, `lmanime`, `wowtpix`, `luciferdonghua`, `animexin`) repeat the same helpers: `re`/`rx`, `decode_entities`, `text_of`, `attr_of`, `parse_cards`, `parse_episodes`, `metadata_fields`, `parse_genres`, `parse_series`, `catalog_url`, `parse_filters`. Five of them import `CatalogQuery`/`has_next_page` from `donghuastream::browse`, which couples unrelated sources to one site's pagination detector. This is ~3,800 lines of Rust where one shared module plus per-source selector tables would do.

`parse_filters` in `dongsub`/`lmanime`/`wowtpix`/`luciferdonghua`/`animexin` returns an all-empty `CatalogFilters` if a regex fails to compile — a silent degraded mode that hides breakage. `animexin`/`wowtpix`/`luciferdonghua` assume an `<input ...><label ...>` filter shape.

**Fix (P2):** extract a `site_template` module with a `Selectors` struct; reduce each source to ~100-200 lines of selector declarations; make regex compilation return `AppError` (no silent empty filters); remove the cross-source import from `donghuastream`.

---

## 6. Dead code and bundle optimisation

### Measured baseline

| Item | Size | Notes |
|---|---|---|
| `dstauri/out` (Next export) | 13 MB | Static SPA, correct config |
| `dstauri/public/` | 7.7 MB | Mostly images |
| `dstauri/node_modules` | 929 MB | Dev-only; not shipped, but affects installs/CI |
| Bundled sidecars | ~120 MB/platform | Dominates installer size; by design per AGENTS §14 |
| `venv/` (repo root, gitignored) | 405 MB / 2462 .py | Legacy dev venv, not shipped |
| `build/` (gitignored) | 2.1 MB | Legacy build artefacts |

### Removable / compressible assets

Unreferenced images in `public/` (zero code references):

| File | Size |
|---|---|
| `assets/icon.png` | 1.92 MB |
| `thumbnail-ph1.jpeg` | 735 KB |
| `connectivity-issues` (no extension) | 646 KB |
| `unauthorised.jpeg` | 591 KB |
| `retriying.jpeg` | 558 KB |
| `empty-state-mascot.jpeg` (duplicate of a used mascot) | 537 KB* |
| `Gemini_Generated_Image_s47bggs47bggs47b.jpeg` | 482 KB |
| `mascot-base.jpeg` | 479 KB |
| `app-icon.jpeg` | 399 KB |

\* listed as used in the earlier count; verify before deletion. Unreferenced set excluding it is ≈5.3-5.8 MB.

Used but oversized: `placeholder-thumbail.jpeg` 806 KB, `loading.jpeg` 677 KB, `empty-state-mascot.jpeg` 537 KB. Converting these three plus the retained mascot to WebP/AVIF at display resolution should save ~1.5-2 MB. Fonts (29/27/40 KB + OFL txts) are fine.

### Dependencies and components with zero consumers

| Item | Evidence |
|---|---|
| `@dnd-kit/core`, `@dnd-kit/sortable`, `@dnd-kit/modifiers`, `@dnd-kit/utilities` | zero imports |
| `zod` | zero imports |
| `recharts` | imported only by unreferenced `components/ui/chart.tsx` |
| `react-player` | imported only by `components/player/player-surface.tsx:5`, which is imported only by `app/stream/page.tsx` — pulls `dashjs` 132 MB + `hls.js` 32 MB + `@mux` 26 MB ≈ 190 MB of node_modules |
| `components/ui/breadcrumb.tsx`, `ui/chart.tsx`, `ui/empty.tsx` | zero importers |
| `components/features/explore/series-drawer.tsx`, `explore/source-dropdown.tsx` | zero importers |
| `components/features/series/episode-list.tsx` | zero importers (superseded by `episode-table.tsx`) |
| `hooks/use-persisted-state.ts` | zero importers (only a test) |
| `sources/mod.rs:83-86` `supports()` | explicitly `#[allow(dead_code)]` |

Note: `lib/utils.ts` re-exporting `cn` from the `cn` package is legitimate (shadcn's `clsx` + `tailwind-merge` replacement) — not dead code. Frontend routes `/item`, `/show`, `/watch`, `/stream` are all reachable from cards/player despite not being sidebar links, so they are not dead.

### Duplication worth consolidating

- Detail components: `item-details.tsx`, `item-detail-view.tsx`, `source-item-details.tsx`.
- Episode list/table variants: `series/episode-table.tsx`, `series/episode-list.tsx` (unused), `downloads/episode-status-table.tsx`, `downloads/episode-status-list.tsx`, `explore/item-episodes-table.tsx`.
- The six Rust scrapers described in §5.5 (~3,800 lines).

### Other config observations

- `next.config.mjs` `remotePatterns` lists only `i.ytimg.com`, `image.animecube.live`, `animekhor.org`, `donghuastream.org` — missing dongsub/lmanime/wowtopix/luciferdonghua/animexin hosts. Since `images.unoptimized: true`, this mainly affects validation; add the real hosts when fixing the source names.
- `AGENTS.md §3` expects `tauri-plugin-clipboard-manager` and `anyhow`; neither is in `Cargo.toml`. The "copyable errors" requirement is therefore not implemented via native clipboard — worth either adding the plugin or documenting the webview-clipboard alternative.
- Player: AGENTS.md wants a `PlayerEngine` abstraction, but `docs/decisions/player.md` justifies keeping `react-player` on `/stream`. If that route is kept, note the dependency cost above; if not, removing it is the single largest frontend dependency win.

### Optimisation plan (ordered by value)

1. Remove `react-player` and its transitive `dashjs`/`@mux`/`hls.js` by consolidating `/stream` onto the `PlayerEngine` abstraction — ~190 MB from node_modules, smaller install/CI time; verify playback parity against the Stitch player design first.
2. Delete the ~5.8 MB of unreferenced `public/` images; convert the retained ~2 MB to WebP/AVIF at actual display size.
3. Uninstall `@dnd-kit/*`, `zod`, `recharts`; delete the six unreferenced components and the unused hook (after confirming no dynamic imports).
4. Consolidate detail/episode components to one presentational implementation each, per AGENTS §9.
5. Refactor the six Rust scrapers into a shared template (~3,800 → ~1,000 lines).
6. Keep the existing Rust release profile; do not add size flags that break debugging of sidecars.

---

## 7. Prioritised remediation checklist

**P0 — security / cannot ship as-is**

- [ ] S1: pin and verify `yt-dlp` updates; validate before install; add checksum-failure test.
- [ ] S2: sanitise `asset_name`, canonicalise containment, verify installer hash/signature, stop auto-opening.
- [ ] Streamplay: validate the **resolved** media URL; fail early with the friendly copyable message; fix `replacement.rs` gate; add regression fixtures.

**P1 — functional / boundary**

- [ ] S3: tighten CSP, asset scope to download dirs only, `withGlobalTauri: false`, remove dev origins from `connect-src`.
- [ ] S4/S5: scope `opener` capability; canonicalise external-player paths.
- [ ] Fix `wowtpix` → `wowtopix` everywhere (module, key, base URL, host check, fixtures, registration) and rewrite its selectors from live HTML; add a live-shape fixture that fails on the old markup.
- [ ] Fix dongsub's single-quoted attribute parsing; confirm real card/episode counts with a live-shape fixture.
- [ ] Extend `SourceEpisode` with the fields the UI needs; populate recommendations and metadata across all sources.
- [ ] Unify pagination so page N really fetches page N (or explicitly declares local pagination).
- [ ] Pin GitHub Actions to commit SHAs (15 warnings).

**P2 — quality / maintainability**

- [ ] S6: constrain legacy import; S7: map ORDER BY through an enum; S8: response size cap, static regexes, redirect host validation.
- [ ] Refactor six duplicate scrapers; remove silent-empty `parse_filters`.
- [ ] Bundle/dead-code removals in §6; add `anyhow`/clipboard plugin or document the deviation.
- [ ] Add `cargo clippy -- -D warnings` + `bun run lint` etc. gates to CI (already partially present per AGENTS §3 — verify after changes).

**Verification before any claim of done:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `tsc --noEmit`, `bun run lint`, `bun run build` (static export), plus live source probes and a runtime Tauri permission probe for the tightened asset scope. None of these were run during this evaluation.

---

## 8. Open questions

1. Should Streamplay episodes be hidden from Explore entirely until a real alternative resolver is built, or should they keep the friendly error? AGENTS §14 currently documents "abandoned" but the code half-implements a guard.
2. Is `/stream` with `react-player` intentional long-term, or a transitional path awaiting `PlayerEngine`? This decides the largest frontend dependency removal.
3. Should `auto_download_app_updates` remain on by default once installer verification is added? The current default is a deliberate product decision in AGENTS §14.
4. Are the six new sources opt-in only, as AGENTS §14 says? If so, their live breakage is less user-visible but still blocks the background replacement worker.
