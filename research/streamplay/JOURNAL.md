# Streamplay reverse-engineering journal

Hard boundaries: research only. No `git` commands. No `dstauri/` edits.
Working area: legacy root files + `research/streamplay/`.
Desktop UA: `Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36`.
Rate limit: >=1.5 s between requests (helper enforces 1.6 s), sequential, budget ~60-80 requests.

Every request is logged to `raw/fetch_log.jsonl` with ts/url/status/bytes/sha256/content_type/note.

---

## 2026-12-03 — setup

- Read `reports/source-fallback.md` (shallow prior investigation: one status fetch, one yt-dlp failure, no unpacking).
- Read `sources.py`: `DonghuaStreamSource.resolve()` (lines 896-956) extracts iframes with
  `data-litespeed-src` / `data-src` / `src`, prefers Dailymotion, then direct mp4/m3u8/webm,
  otherwise falls back to `players[0]` (the Streamplay embed). No Streamplay-specific handling exists.
- Read `downloader.py`: `VideoDownloader.download_urls()` calls `sources.resolve_for_download(clean_url)`
  at line 544, takes `resolved["url"]`, **does not pass any headers to yt-dlp** (no `http_headers` option anywhere).
  Retry budget: `retries=10`, `fragment_retries=10`, `socket_timeout=30`, outer `max_retries` (default 3) with backoff.
- Read `script.py`: argparse at 1039; `-u/--url` + `-d/--dir` + `-q/--quality` is the custom-URL single-episode path
  (line 1145) calling `run_download_with_events()` -> `VideoDownloader.download_urls()`.
- Confirmed tools available: `python3` 3.14.3, `curl`, `yt-dlp`, `ffprobe`, `mpv`.
- Created `fetch.py` (rate-limited, logging fetch helper) and this journal. No legacy file modified.

### Request 1 — baseline embed page

- Command: `python3 research/streamplay/fetch.py 'https://play.streamplay.co.in/embed/c095b606-6da2-4772-8fff-83409809148a' raw/embed_ep1.html 'baseline embed page, uuid from reports/source-fallback.md'`
- Expected: HTTP 200 HTML with a player.
- Result: **HTTP 500, 0 bytes**, `content-type: text/html; charset=UTF-8`, sha256 of empty string.
  This contradicts `reports/source-fallback.md` (2026-11-27: HTTP 200, text/html). Possible causes: site outage,
  a WAF returning 500 for urllib's TLS/header fingerprint, or the UUID being stale. Need to distinguish.
- Action: extended `fetch.py` to also save `<outfile>.headers.json` so response headers are recorded for every capture.

### Request 2 — same URL via curl, full browser headers, IPv4

- Command: `curl -4 -sS -m 20 -o raw/embed_ep1_curl.html -D raw/embed_ep1_curl.hdr \
    -A '<desktop UA>' -H 'Accept: text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8' \
    -H 'Accept-Language: en-US,en;q=0.9' -H 'Upgrade-Insecure-Requests: 1' \
    -H 'Sec-Fetch-Dest: document' -H 'Sec-Fetch-Mode: navigate' -H 'Sec-Fetch-Site: none' \
    'https://play.streamplay.co.in/embed/c095b606-6da2-4772-8fff-83409809148a'`
- Expected: 200 HTML if urllib's fingerprint was the issue.
- Result: **HTTP/2 500, 0 bytes**, `server: LiteSpeed`, `content-length: 0`, `date: Thu, 03 Dec 2026 09:03:48 GMT`,
  remote IP `135.181.213.22`, 7.74 s. Identical to urllib result. Not a UA/TLS fingerprint issue.

### Requests 3-5 — fresh UUIDs from live DHS pages

- Commands: `fetch.py` on three DHS episode pages (ep2 `...episode-2-15...`, ep3 `...episode-3-16...`, ep4 `...episode-4-17...`).
- Expected: live pages with iframe embeds.
- Result: all HTTP 200, ~244 KB each. Extracted with
  `grep -oE '(data-litespeed-src|data-src|src)="[^"]*streamplay[^"]*"'`:
  - ep2 → `//play.streamplay.co.in/embed/b680c2aa-4913-4248-9edb-8ad28d151391`
  - ep3 → `//play.streamplay.co.in/embed/e52f18f7-5aa9-4aaf-bc00-8a974f67314a`
  - ep4 → `//play.streamplay.co.in/embed/aa23b6b0-3b21-49cc-9668-06f52d2b78c5`
  These are fresh (fetched today), not the stale UUID from the November report.

### Requests 6-9 — all three fresh embeds + host root

- Commands: `fetch.py` on each embed and on `https://play.streamplay.co.in/`.
- Expected: at least one 200 HTML page to analyse.
- Result: **all four HTTP 500, 0 bytes**, identical sha256 of empty body.
  The 500 is host-wide, not UUID-specific. Likely the origin's PHP/app layer is down or the
  LiteSpeed vhost returns 500 for every request. Next: test http (port 80), alternate hostnames,
  a `Referer` from DHS, and an independent network path (webfetch) to rule out local network.

### Requests 10-13 — http, alternate hostnames, DHS Referer (background batch)

Commands (all `python3 research/streamplay/fetch.py ...`, sequential, 1.6 s floor):

1. `fetch.py 'http://play.streamplay.co.in/embed/b680c2aa-...' raw/embed_http.html 'plain HTTP port 80 probe'`
   → **HTTP 500, 0 bytes**, `content-type: text/html;charset=UTF-8`. Logged as fetch_log line 10.
   Even plaintext port 80 returns the same empty 500.
2. `fetch.py 'https://streamplay.co.in/' raw/root_nodomain.html 'bare domain probe'`
   → **`TimeoutError: _ssl.c:1063: The handshake operation timed out`** (25 s). NOT logged:
   `fetch()` raised before `log()` was reached, so no fetch_log line. No output file written.
3. `fetch.py 'https://www.streamplay.co.in/' raw/root_www.html 'www host probe'`
   → same **SSL handshake timeout**. NOT logged, no output file.
4. `fetch.py 'https://play.streamplay.co.in/embed/b680c2aa-...' raw/embed_with_referer.html
   'embed with DHS Referer' --header 'Referer: https://donghuastream.org/'`
   → **HTTP 500, 0 bytes**. Logged as fetch_log line 11. A DHS `Referer` does not unlock the page.

### Independent network-path checks (not via fetch.py, not in fetch_log)

- `webfetch('https://play.streamplay.co.in/embed/b680c2aa-...', format=html, timeout=20)`
  → `{"error":{"type":"unknown","message":"Transport error (GET ...)"},"content":[]}`.
  Independent fetcher also cannot retrieve the page — not a local-network artifact.
- `webfetch('https://web.archive.org/cdx/search/cdx?url=play.streamplay.co.in/embed/*&output=json&limit=20&filter=statuscode:200&fl=timestamp,original,statuscode,digest', timeout=30)`
  → `Request timed out`. No archived capture list obtained.
- `getent ahosts play.streamplay.co.in` → `64:ff9b::87b5:d516` (NAT64) and `135.181.213.22` (IPv4).
  `getent ahosts streamplay.co.in` → `64:ff9b::416c:c2d` and `65.108.12.45`.
  The `play.` vhost resolves to 135.181.213.22; curl showed `server: LiteSpeed` there.

### 2026-12-03 — PAUSED by user (CLI hotfix)

- User instructed: **STOP PROBING NOW**, no further network requests, flush to disk, no git commands,
  do not touch `dstauri/`.
- No further network calls were made after the DNS check. No git commands were run at any point.
- `dstauri/` was never touched.
- Research stopped at **stage 1 of 6** in the requested chain: the embed page itself could not be
  retrieved, so no player library, JS bundle, config object, deobfuscation, media URL, header,
  Range, or DRM analysis was possible.
- Request accounting: **11 logged HTTP requests** in `raw/fetch_log.jsonl` + **2 unlogged SSL-handshake
  timeouts** (bare/www domains) + **2 external webfetch attempts** (embed transport error, Wayback
  CDX timeout) = **15 attempts total**, well under the 60-80 budget. Rate limit was respected by
  `fetch.py` (1.6 s floor) for all logged requests.
- Deliverables **not started** because there is no captured embed body to build them from:
  `streamplay_probe.py`, `streamplay_source.py`, `tests_streamplay.py`, `PROOF.md`, `INTEGRATION.md`.
  Creating them from guesswork would violate the "never fabricate" rule. See `FINDINGS.md`.
