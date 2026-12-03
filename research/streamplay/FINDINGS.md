# Streamplay — findings

Status: **blocked, no capture, no implementation.** Written after the probe was
stopped; nothing here is inferred from memory.

## What we tried

| Attempt | Result |
|---|---|
| `http://play.streamplay.co.in/embed/<id>` (port 80) | **HTTP 500, 0 bytes**, `content-type: text/html;charset=UTF-8` |
| `https://play.streamplay.co.in/embed/<id>` | **HTTP 500, 0 bytes** |
| Same embed with a DonghuaStream `Referer` | **HTTP 500, 0 bytes** — the referer does not unlock it |
| `https://streamplay.co.in/` (bare) | `TimeoutError: _ssl.c:1063: the handshake operation timed out` (25 s) |
| `https://www.streamplay.co.in/` | same SSL handshake timeout |
| `webfetch` on the embed URL (independent client) | transport error — not a local-network artefact |
| Wayback CDX for `play.streamplay.co.in/embed/*` | request timed out; no archived capture list |

DNS resolves (`play.` → 135.181.213.22, `server: LiteSpeed`), so the host is
alive; it answers the embed path with an empty 500.

## Why this stops the work

The chain was: embed page → player library → JS bundle → config object →
deobfuscation → media URL → required headers → Range/DRM behaviour. It broke at
step one: with no embed body there is no player to analyse. Writing
`streamplay_probe.py`, `streamplay_source.py`, `tests_streamplay.py`, `PROOF.md`
or `INTEGRATION.md` from guesswork would fabricate behaviour, which this project
does not do.

## Recommendation

Keep Streamplay out of the source list. Episodes currently hosted there are
served by the six opt-in sources added in 1.1.3 (animecube.live, DongSub,
LMAnime, WowtPix, Lucifer Donghua/Mister Donghua, AnimeXin) plus the ranked
DonghuaStream mirrors (Dailymotion → OK.RU → Rumble → Streamplay → direct).
The existing `ReplacementOptionsDialog` already lets a user point an episode at
a working URL, so a dead Streamplay embed is recoverable without a Streamplay
client.

Revisit only if the embed starts returning a body, or if someone supplies a
captured response (HTML + JS bundle + network log) — the analysis then restarts
at step two with real evidence.

## Request accounting

11 logged requests in `raw/fetch_log.jsonl`, 2 unlogged SSL-handshake timeouts,
2 external `webfetch` attempts = 15 total, well inside the 60–80 budget. The
fetcher's 1.6 s rate floor was respected for every logged request. No git
commands were run during the probe; `dstauri/` was not touched.
