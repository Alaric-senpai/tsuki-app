# DonghuaStream 1.1.5 research

> **Status:** implemented in 1.1.5. The parser contract in §3, the label table in §5 and the pagination
> rules in §6 are what `tsuki-core/src/sources/donghuastream/` now does; §8 lists the tests that lock them
> down and §9 the fixtures they read. Two §10 questions were answered while implementing: mirrors are tried
> in rank order without a UI picker, and `NtoM`/`N~M` ranges stay one episode (`is_compilation=true`).

Research captured 2026-12-01 10:44–11:29 +0300 with desktop UA
`Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36`,
>=0.75 s between requests, ~110 site requests total. Raw captures and per-request log are in
`/tmp/opencode/dhs-research/{raw,fetch_log.jsonl}`; durable fixtures are listed in §9.

Code was read at 10:44 from `src-tauri/src/sources/donghuastream/{mod,browse}.rs`,
`src-tauri/src/sources/{mod,streamplay}.rs`; the parent session started moving those files into
`src-tauri/crates/tsuki-core/` during this research, so function names below are logical, not path assertions.

## 1. Bottom line (what breaks today, ranked)

1. **The episode resolver ignores the real mirror list.** 45 of 46 sampled episode pages have
   `<select class="mirror" name="mirror" onchange="loadMi(this);">` whose option values are base64
   `<iframe>` snippets. `players()` in `mod.rs` (read at lines 200–226) only scans literal `<iframe>`/`<video>`
   tags; it never reads `<option value>`. Consequently the app picks the default iframe only.
   Evidence: `python3 analyze.py mirrors raw/ep_539to540.html` → 4 decoded options; same script over 42
   episode pages → 125 options, all with `data-index`. Fixture `episode_all_mirrors.html`.
2. **Dead-default episodes are refused although a working mirror is on the same page.** 6/42 sampled
   pages have a Streamplay default iframe plus a Dailymotion/OK/Rumble mirror in the select. Example:
   `episode_streamplay_default_dailymotion_mirror.html` (default `play.streamplay.co.in/embed/...`,
   option 2 decodes to `https://geo.dailymotion.com/player/x19jsm.html?video=...`). Today
   `resolve_for_download` returns the Streamplay "no working alternative" error instead of the mirror.
3. **Numbering is silently truncated.** `parse_episodes` (browse.rs lines 364–419) takes the first
   `\d+` from `.epl-num`. `539to540 (Good Sub)(4K)` → `539`; `48 [124] (4k)` → `48` (loses continuous 124);
   `Full✅(Good Sub)(4K)` → **`4`** from `4K`; `On Break 💔😢` → no digit in label, falls back to URL
   `episode-53-177` but stores `53`. Evidence: 742 episode rows parsed from 8 series pages; shape counts
   in §5. Fixtures `series_long_314_episodes.html`, `series_movie_parts_full.html`, `episode_hiatus_no_player.html`.
4. **Filter model is too small.** The live form has `genre[]` (23), `season[]` (10), `studio[]` (49),
   `status`, `type`, `sub`, `order`. Current `CatalogQuery` has only `genre/order/status/kind`; `season`,
   `studio` and `sub` cannot be expressed. Verified with
   `re.findall(r'name="(?:genre\[\]|season\[\]|studio\[\]|status|type|sub|order)"', html)` on `raw/catalog_p1.html`
   → 23/10/49/5/9/4/6 matches (see §6).
5. **Rumble mirrors rot; a single mirror is not enough.** Of 5 live Rumble embeds probed, 4 returned
   HTTP 410 and 1 returned 200 (`probes.py` output in §7). The 200 page carries a canonical slug
   (`https://rumble.com/v7hw7tg-realm-walker-11.html`) different from the embed id.
6. **Some base64 options are not video at all.** `episode_base64_text_options.html` has two options
   whose values decode to the plain text `Becouse Of Video Size(12gb) ... DOWNLOAD FULL VIDEO ...
   I uploaded this movie in Parts 1,2,3,4`. A parser that assumes every decoded option is an iframe
   will emit junk candidates.
7. **Download-only and announcement pages share one generic error.** `episode_hiatus_no_player.html`
   has `<div class="bixbox episodedl">` but no player and no download link ("On Break");
   `episode_download_links.html` has mirrors **and** `.mctnx/.soraddlx/.soraurlx` links
   (`vikingfile.com`, `transfernow.net`). Both currently say only "did not expose a playable video".

## 2. Evidence log (commands run, dates)

| When (+0300) | Command / action | Result |
|---|---|---|
| 10:44 | `curl -sS -o /dev/null -w '%{http_code} %{size_download}' -A "$UA" https://donghuastream.org/` | `200 104116` |
| 10:44 | `python3 batch1.py` (helper `fetch.py`: urllib + UA + 0.75 s gap, logs status/headers/sha256) | 8 pages: episode, series, catalog p1/p2/p3, `?status=ongoing` p1/p2, `?s=renegade+immortal` |
| 10:49 | `python3 batch2.py` | season/studio/sub/type/order filters, `/anime/pagg/2/`, empty + unicode search, `/pagg/2/?s=...` |
| 10:52 | `python3 batch3.py` | `sub=sub`, `genre[]=action`, `type=tv`, `order=popular`, `?s=a`, `/pagg/2/?s=a`, `?s=...&page=2`, `/anime/page/2/` |
| 10:53 | `python3 batch_series.py` | 7 more series pages |
| 10:55–10:59 | `python3 batch_eps.py`, `batch_eps2.py` | 41 episode pages across 8 series + retries; 3 transient DNS failures at 10:56 retried successfully |
| 11:04 | `python3 probes.py` (redirect handler disabled, headers printed) | 404/redirect/Cloudflare/geo-player/Rumble/Streamplay results in §7 |
| 11:16 | `python3 probes.py`-style probe of 4 Rumble embeds | 3×410, 1×200 |
| 11:04–11:23 | `yt-dlp --version`; `for ex in ...; do yt-dlp --list-extractors | grep -i "$ex"; done`; `yt-dlp --simulate --skip-download --print ... URL` | extractor availability in §4; Dailymotion simulation timed out at 40 s, OK.RU errored |
| 11:18–11:22 | `fetch.py` on movie-part/full/hiatus pages | `episodedl`, base64 text options, download links |
| 11:23 | probe of sister domains | `donghuastream.co.in` → 301 to `u888one.help`; `donghuastream.in` timed out |
| 11:27 | filter probes `type=ona`, `sub=raw`, `genre[0]` p2 | 20 / 0 / 20 cards |

Analysis helpers used repeatedly (all in `/tmp/opencode/dhs-research/`):
`python3 analyze.py mirrors FILE` (decodes option base64 with padding normalization),
`python3 analyze.py cards FILE` (extracts `/anime/<slug>` cards + next links),
`python3 episodes.py raw/series_*.html` (eplister rows), `python3 summary.py raw/ep_*.html`
(hosts per page, mirror/default counts).

## 3. Mirror contract

### 3.1 Verified markup

Verbatim from `episode_all_mirrors.html` (same as old fixture URL):

```html
<select class="mirror" name="mirror" onchange="loadMi(this);">
<option value="">Select Video Server</option>
<option value="PGlmcmFtZSBmcmFtZWJvcmRlcj0iMCIgd2lkdGg9IjY0MCIgaGVpZ2h0PSIzNjAiIHNyYz0iaHR0cHM6Ly9nZW8uZGFpbHltb3Rpb24uY29tL3BsYXllci94MTlqc20uaHRtbD92aWRlbz1rNmFpSThzOE11cUZ5a0lLajY2IiBhbGxvd2Z1bGxzY3JlZW4gYWxsb3c9ImF1dG9wbGF5OyBmdWxsc2NyZWVuOyBwaWN0dXJlLWluLXBpY3R1cmU7IHdlYi1zaGFyZSI+PC9pZnJhbWU+" data-index="1">
Dailymotion English indo (ADS)</option>
<option value="...um9tYmxlLmNvbS9lbWJlZC92N2J6NGo..." data-index="2">
Rumble All Sub Player</option>
<option value="...cGxheS5zdHJlYW1wbGF5LmNvLmluL2VtYmVk..." data-index="3">
All sub player</option>
<option value="PGlmcmFtZSB3aWR0aD0iNTYwIiBoZWlnaHQ9IjMxNSIgc3JjPSIvL29rLnJ1L3ZpZGVvZW1iZWQvMTUyMjQxMTgzODEyMzU/bm9jaGF0PTEiIGZyYW1lYm9yZGVyPSIwIi...==" data-index="4">
Ok ru English</option>
</select>
```

Decoded option 4: `<iframe width="560" height="315" src="//ok.ru/videoembed/15224118381235?nochat=1" ...>`.

### 3.2 Parsing contract (testable)

- **Selector**: `(?is)<select[^>]*class="mirror"[^>]*>(.*?)</select>`. Exactly one per player page
  (42/42 captured); all carried `onchange="loadMi(this);"`. Do not hardcode that attribute.
- **Options**: `(?is)<option\s+value="([^"]*)"([^>]*)>(.*?)</option>`. Always double-quoted in the sample.
  Decode HTML entities in both value and label defensively (none observed in labels: 0 matches for `&`/`&#`
  across 125 options), trim label to text.
- **Placeholder**: `value=""` → skip. Real options carry `data-index="N"`; N starts at 1 and is contiguous
  in every captured page (125/125 options had `data-index`; indexes 1..1, 1..2, 1..3, 1..4, 1..5 observed).
  Do not assume N is contiguous — treat it as display order only.
- **Base64**: standard alphabet with `+`/`/`; padding present on 96/125, absent on 29/125.
  Normalize by stripping whitespace and appending `=` to a multiple of 4 before decoding UTF-8.
  Values contained no embedded whitespace/newlines in the sample.
- **Decoded payload**: usually a complete `<iframe ...></iframe>`. Attribute quoting was double in all
  125 decoded snippets; still accept single quotes. Accept `src`, `data-src`, `data-litespeed-src` in that
  order; skip `about:blank` and empty. Protocol-relative `//ok.ru/...` occurred in 38/125 options —
  run through `absolute_media_url` before handing to yt-dlp.
- **Non-iframe payload**: `episode_base64_text_options.html` options 3 and 4 decode to plain English text
  (two CRLF-separated sentences, no `<`). Classify as `MirrorKind::Notice`, never as a video candidate.
  Option *labels* are unreliable (`Dailymotion Multi Sub Ads`, `Dailymotion Eng indo`, `All Sub Player`,
  `Rumble All Subtitles`, `Ok.ru English`, `V Player English`, `Dailymotion server`, `Rumble`); detect hosts
  from decoded URLs only.
- **Default iframe**: still present and must be parsed as a fallback:
  `<iframe data-lazyloaded="1" src="about:blank" ... data-litespeed-src="https://geo.dailymotion.com/player/x19jsm.html?video=...">`.
  `episode_two_iframes.html` has a second real `<iframe class="rumble" src="https://rumble.com/embed/...">`
  outside the select. In 45 sampled pages there was **no** case of an iframe with no select; implement the
  fallback anyway.
- **No player**: `episode_hiatus_no_player.html` has `.episodedl` but no select and no iframe
  (the two `iframe` string matches are inside minified LiteSpeed JS). Emit distinct, copyable errors for
  "announcement/hiatus (no video)" vs "download-only (links found)" instead of the generic message.

### 3.3 Mirror ranking

For **download** (yt-dlp): Dailymotion canonical page → Rumble canonical (probe first; 3/4 sample were 410)
→ OK.RU canonical (extractor exists but live run errored here) → direct file / file-host link
(`vikingfile.com`, `transfernow.net`; no extractor, only usable if the link resolves to a file) →
Streamplay last (no extractor, dead). For **in-app playback**: Dailymotion (geo player or canonical via
`HtmlVideoEngine`/mpv), Rumble, OK.RU, Streamplay last. Always keep the original page URL as `video_id`
so candidate switches do not create duplicate library entries.

## 4. Host / extractor table

Checked with `yt-dlp --version` → `2026.08.19` and `yt-dlp --list-extractors`:

| Host / iframe URL shape | Canonical URL to hand to yt-dlp | Extractor (verified) | Headers / notes |
|---|---|---|---|
| `https://geo.dailymotion.com/player/x19jsm.html?video=<id>` (also `xir9c`, `xjrzt`) | `https://www.dailymotion.com/video/<id>` | `dailymotion` | `dailymotion_direct()` already normalizes this. `x19jsm` is a **player_id**, not a video id: geo player HTML contains `"player":{"player_id":"x19jsm","profile":{"profile_id":"x2ufyx6","organization_id":"x58frq"}}`. Player ids vary across sample (23× `x19jsm`, 9× `xir9c`, 3× `xjrzt`), so never pin one. `yt-dlp --simulate` on the canonical URL produced **no output after 40 s** in this environment — support confirmed by extractor list only, not live. |
| `https://rumble.com/embed/<embedid>/?pub=<pub>` | Read `<link rel="canonical" href="https://rumble.com/<slug>.html">` from the embed page; fall back to embed URL | `Rumble`, `RumbleChannel`, `RumbleEmbed` | Probe statuses: 4× **410 Gone** (`v7bz4je`, `v7cu5bi`, `v6q56s3`, `v6g68by` – five probed, only `v7fpuvy` 200). Embed pages set `__cf_bm` cookie; no custom Referer needed to fetch the page. |
| `//ok.ru/videoembed/<id>?nochat=1` | `https://ok.ru/video/<id>` (found in embed page JSON: `"url":"https://ok.ru/video/15224118381235"`) | `Odnoklassniki` (grep for `okru` is empty; the name is different) | Embed page 200, sets `_okAtTraceIds`. Live `yt-dlp --simulate` errored: `the JSON object must be str, bytes or bytearray, not dict` — verify before relying on it. Protocol-relative src must be absolutized. |
| `https://play.streamplay.co.in/embed/<token>` | none | **none** (`grep -i streamplay` → empty) | Embed page 200/LiteSpeed, but no working playback per project history. Never hand to yt-dlp. |
| `https://vikingfile.com/f/<id>`, `https://www.transfernow.net/dl/...` | same URL (a landing page, not a direct file) | **none** | Found in `.soraurlx a` and `.iconx a`. Treat as download-only fallback; do not rank above embed hosts. |
| `*.blogspot.com`, `www.fecbok.com`, `pindrive.com.br` | n/a | n/a | Commenter profile links in page HTML, not resolvers. Do not use as fallback. |

## 5. Episode label contract + decision table

**Sample size**: 742 rows from 8 series pages (`against` 314, `battle...S5` 174, `renegade-immortal1` 169,
`a-record...S3` 48, `a-record...S4` 53, `a-will-eternal-S4` 21, `spiritual-realm-walker` 14,
`link-click-S3` 2) plus 46 fetched episode pages including 2023–2026 releases.
Shape counts from `python3` classifier over all eplister rows:
`N (decor)` 383, `plain N` 291, `N [C]` 48, `N~M` 12, `NtoM` 5,
`Part N` (movie pages) 8, `Full…` 1, `On Break` 1, typo `494l5` 1, `169 Preview` 1, `51 4k` 1.
46 episode pages were fetched in total; 42 were machine-summarised in `summary.json`.

Episode pages carry the authoritative label in a **meta attribute**, not text:
`<meta itemprop="episodeNumber" content="539to540 (Good Sub)(4K)">` (grep on `ep_539to540.html`).
Grab `content=`, then parse; do not reuse the series-page `.epl-num` text when the episode page is available.

Proposed pure function:

```text
parse_episode_label(text: &str, url: &str) -> {
  season: Option<u32>,        // from series slug -season-N / SN, never from the label
  local: Option<u32>,         // season-local episode number
  continuous: Option<u32>,    // bracket / URL second number, when present
  is_compilation: bool,       // range, Full, or multi-part bundle
}
```

Rules, in order:
1. Strip decorations `(...)`, `4k/4K`, `Good Sub`, `Download Link`, `✅`, emoji, `Preview` **before**
   looking for a number. The `(4K)` token is the source of today's `Full → 4` bug.
2. `N [C]` → `local=N, continuous=C` (bracket wins; URL's second number can disagree:
   `...season-3-episode-3-78-...` carries label `3 [79]`, while `2 [78]` is the previous row — observed in
   `series_a-record-of-mortals-journey-to-immortality-season-3-2.html`).
3. `NtoM`, `N~M`, `N~M-PartK`, and typo `NlM` (`494l5` on URL `...episode-495-...`) → `local=N`,
   `continuous=N`, `is_compilation=true`; keep full label for display.
4. URL fallbacks, in order: `-episode-N-C` (two numbers), `-episode-N`, `-part-N`/`-partN`.
   Do **not** treat a bare second URL number as authoritative when a bracket exists.
5. `Part N` / `-partN` / `-part-N` → `local=N`, `is_compilation=false` (a movie part is one item).
6. `Full…` / `-full-movie` → `local=None`, `continuous=None`, `is_compilation=true`.
7. No digits anywhere (e.g. `On Break 💔😢`) → try URL, else `None`s; never guess from `4K`.

| Observed label | URL slug | season | local | continuous | is_compilation |
|---|---|---|---|---|---|
| `539to540 (Good Sub)(4K)` | `episode-539to540` | None | 539 | 539 | true |
| `525~527 (Good Sub)(4K)` | `episode-525527` | None | 525 | 525 | true |
| `494l5 (Good Sub)(4K)` | `episode-495` | None | 494 | 494 | true (typo) |
| `486~490-Part2 (Good Sub)(4K)` | `episode-486490-part2` | None | 486 | 486 | true |
| `48 [124] (4k) COMPLETE ✅` | `episode-48-124` | 3 (slug) | 48 | 124 | false |
| `37 [113]` | `episode-37-113` | 3 (slug) | 37 | 113 | false |
| `21 (Good Sub)(4K)+(Download Link)` | `episode-21` | 4 (slug) | 21 | None | false |
| `167 [252] (Good Sub)(4K)` (user-reported, not re-captured here) | `episode-167` | 5 (slug) | 167 | 252 | false |
| `Part 3 Complete ✅ (Good Sub)(4K)` | `...-part-3` | None | 3 | None | false |
| `Full✅(Good Sub)(4K)+(Download Link)` | `...-full-movie` | None | None | None | true |
| `On Break 💔😢` | `episode-53-177` | 4 (slug) | 53 | 177 | false |
| `169 Preview` | `episode-169` | None | 169 | None | false |

## 6. Catalog / search / filter contract (verified URLs)

`curl`/`fetch.py` results (all 200 unless noted). Card sets compared with `python3 analyze.py cards`,
which extracts unique `/anime/<slug>` ids from `<a itemprop="url">`.

| URL | Result | Evidence |
|---|---|---|
| `/anime/` | 200, 20 cards, body next `<a href="?page=2" class="r">Next …</a>` | `catalog_filters_and_next.html` |
| `/anime/?page=2`, `?page=3` | 200, 20 cards each; overlap with previous page **0**; next links `?page=3`, `?page=4` | `raw/catalog_p{1,2,3}.html` |
| `/anime/?page=2&status=ongoing` | 200, 20 cards, overlap with page 1 **0**; next link `?page=3&status=ongoing` | `catalog_filtered_page2.html` — settles the earlier suspicion: `?page=N` **does** work with filters |
| `/anime/?page=2&season%5B%5D=2026` | 200, distinct; next link rewrites to `?page=3&season%5B0%5D=2026` | site-generated indexed key; `genre[0]` also works (`?page=2&genre%5B0%5D=action` → 20 distinct cards) |
| `/anime/?genre%5B%5D=action`, `?order=popular`, `?status=completed`, `?status=hiatus`, `?season%5B%5D=2026`, `?studio%5B%5D=soyep` | 200; 20/20/20/2/20/9 cards respectively | filters are usable |
| `/anime/?type=ona`, `?sub=sub` | 200, 20 cards each | usable |
| `/anime/?type=tv`, `?sub=dub`, `?sub=raw` | **200, 0 cards** | no matching rows in the catalogue, not a broken query string (form values confirmed in HTML) |
| `/anime/pagg/2/` | **404** | path-style pagination is dead; use `?page=N` |
| `/anime/page/2/` | 200, but returns the **same cards as page 1** | old path style silently ignores pagination |
| `/?s=renegade+immortal` | 200, 3 cards, no next link | `?s=...&page=2` returns the same 3 cards → search ignores `page=` |
| `/pagg/2/?s=a` | **200**, 10 distinct cards, next link `/pagg/3/?s=a` | `search_page1.html`, `search_pagg2.html` — search pagination **is** `/pagg/N/?s=` |
| `/pagg/2/?s=renegade+immortal` | **404** | only because that query has no page 2; the URL shape itself is correct |
| `/?s=` | 200, homepage-like results + `/pagg/2/?s` link | app should treat empty `search` as catalog mode |
| `/?s=%E4%BF%AE%E4%BB%99` (修仙) | 200, 4 relevant cards | unicode works with `%`-encoding |

`has_next_page` (browse.rs lines 574–582) deliberately ignores `<link rel="next">` in `<head>` (present
on every catalog page, always pointing to `/anime/pagg/2/`) and matches the body anchor
`<a href="?page=2" class="r">Next …</a>`. That behaviour is correct; keep it. For search, the body anchor
is `<a class="next page-numbers" href="https://donghuastream.org/pagg/2/?s=a">Next &raquo;</a>`, also matched.

Filter form in `catalog_filters_and_next.html`: 23 `genre[]`, 10 `season[]` (2017–2026), 49 `studio[]`,
5 `status` radios (first value `""`), 9 `type` radios (first `""`), 4 `sub` radios, 6 `order` radios.
`parse_filters` only collects `genre[]`; orders/statuses/kinds are hardcoded tables that happen to match
the current form exactly. Extend `CatalogQuery` with `season: Vec<String>`, `studio: Vec<String>`,
`sub: String`; URL-encode bracketed names as `season%5B%5D=` / `studio%5B%5D=`.

**Series pages**: `eplister` is not paginated (314, 174, 48 `li` rows in a single block; `pagg`/`page=`
counts inside the block are 0). Duplicate URLs: 0 in all 8 sampled series. Movie series contain
`-partN`, `-part-N` and `-full-movie` URLs plus `Full`/`Part N` labels. `ancient-vengeance` has
`<div class="eplister">…<ul></ul></div>` (zero episodes).

## 7. Edge cases & runtime facts

- **404**: `https://donghuastream.org/this-page-does-not-exist-123456/` → 404, `Server: cloudflare`,
  `CF-RAY: …`, `Cache-Control: no-cache, must-revalidate, max-age=0, no-store, private`; body is the normal
  WordPress 404 template. `/anime/pagg/2/` and out-of-range `/pagg/2/?s=…` give the same shape.
- **Rate limiting**: no HTTP 429 and no challenge page observed across ~110 requests (status codes logged
  in `fetch_log.jsonl`; challenge pages would have appeared as non-HTML or 403/503 responses).
  Every donghuastream.org response has `Server: cloudflare` + `CF-RAY`; some show `CF-RAY …-GVA`, others `-BUD`
  (different egress locations), harmless.
- **Cookies**: **no `Set-Cookie` from `donghuastream.org`** in any fetch — the site needs no cookies.
  Third parties set their own: Dailymotion `v1st`, OK.RU `_okAtTraceIds`, Rumble `__cf_bm` bot cookie.
- **Redirects**: `http://donghuastream.org/anime/` → **301** `Location: https://donghuastream.org/anime/`.
  `https://www.donghuastream.org/anime/` → **200 directly** (no redirect, duplicate content).
  `/anime` (no slash) → 200 directly. `DONGHUASTREAM_BASE` normalisation is still desirable.
- **Transient network**: 3 consecutive DNS failures (`[Errno -3] Temporary failure in name resolution`)
  at 10:56; retries succeeded. Rust `fetch_text` already retries transport errors once — keep it.
- **Geo player**: `geo.dailymotion.com/player/x19jsm.html?video=<id>` is Dailymotion's *Player Embed
  v0.168.0* configured by `player_id` (`x19jsm`, `profile_id x2ufyx6`, `organization_id x58frq`); the video
  is the `video=` query param. Canonical playback target is `https://www.dailymotion.com/video/<id>`.
  Player ids in the wild are not stable (23× `x19jsm`, 9× `xir9c`, 3× `xjrzt`).
- **Rumble**: 410 is common (4/5 sampled). Extract `canonical` from a 200 embed page before choosing it.
- **Search**: empty `?s=` and unicode `?s=修仙` both return 200; `?s=…&page=2` is ignored.
- **Other sources on the pages**: sister domain `https://donghuastream.co.in/anime/<slug>/` is linked in
  article bodies (`raw/ep_renegade-immortal1_04.html`), but the root now **301s to `https://u888one.help/`**
  — not a usable fallback. `donghuastream.in` appears only in JSON-LD `sameAs` and timed out.
  `mrgiantanime.blogspot.com`, `www.fecbok.com`, `pindrive.com.br` are commenter profile URLs, not
  resolvers. No Telegram/`t.me/` links found. `streamplay.rs::find_alternatives` only searches YouTube
  (`ytsearch8:`), so it would **not** find any of the embedded mirrors or download links above.

## 8. Implementation checklist + test list

### Functions (as checklist)

- [ ] `mirrors(html) -> Vec<Mirror>` in the DonghuaStream episode module: locate the single
      `.mirror` select, skip `value=""`, base64-normalize/decode, parse `<iframe>` from the decoded
      payload, classify `Video { url, host, label, index }` vs `Notice(text)`, absolutize protocol-relative
      URLs, dedupe by URL. Unit tests below.
- [ ] `default_players(html) -> Vec<String>`: keep existing `<iframe>`/`<video>` scan for the case where
      the select is absent; prefer real `src` over `about:blank` + `data-litespeed-src`; include a second
      in-DOM iframe (`episode_two_iframes.html`).
- [ ] `itemprop_label(html) -> Option<String>`: read `<meta itemprop="episodeNumber" content="…">`.
- [ ] `download_links(html) -> Vec<DownloadLink>`: `.iconx a[href]` (quick button) and
      `.mctnx .soraddlx .soraurlx a[href]` (labelled "Click here to download"); skip social/share anchors
      inside `.episodedl`. Emit a dedicated error when `episodedl` exists but both mirror list and links are empty.
- [ ] `parse_episode_label(text, url) -> EpisodeLabel` per §5, used by `parse_episodes` instead of
      `digits_re().find(...)`; keep `number_text` verbatim for display. `Full` must yield `None` local.
- [ ] `parse_page` changes: build candidates in rank order from mirrors + default players + download links;
      never return a Streamplay candidate while a non-Streamplay candidate exists.
- [ ] `resolve_candidates(page_url, html) -> Vec<ResolvedMedia>`: all candidates share `video_id`
      from the page URL; `resolve_for_download` walks the list, handing each to yt-dlp and only reporting
      after each candidate fails (no silent swap of the archive id).
- [ ] `parse_filters` extension: scrape `season[]`, `studio[]`, `sub` in addition to `genre[]`; extend
      `CatalogQuery` and `catalog_url` to emit the verified query strings in §6.
- [ ] `has_next_page` correctness: keep ignoring `<link rel=next>`; keep matching body `Next`/`&raquo;`
      anchors; ensure search uses `/pagg/N/?s=` and that page 2 is never requested when no next link exists.
- [ ] `series_page_has_next(html) -> bool`: always false today; do not add path-style pagination.

### Fixture-backed tests (12)

1. `mirrors_decode_all_four_options` — `episode_all_mirrors.html`: 4 `Video` mirrors, hosts in order
   `geo.dailymotion.com, rumble.com, play.streamplay.co.in, ok.ru`, indexes `1..4`; option 4 src is
   `//ok.ru/videoembed/15224118381235?nochat=1` before absolutization.
2. `mirrors_accept_unpadded_base64` — same fixture: first option length 284, no trailing `=`; decode equals
   `...?video=k6aiI8s8MuqFykIKj66`.
3. `streamplay_default_is_replaced_by_mirror` — `episode_streamplay_default_dailymotion_mirror.html`:
   `default_players()[0]` host is Streamplay, but `resolve_candidates` starts with a Dailymotion URL.
4. `only_streamplay_keeps_the_fallback_error` — `episode_streamplay_only.html`: one candidate, host
   Streamplay; caller still reports the existing actionable error.
5. `base64_plain_text_options_are_not_videos` — `episode_base64_text_options.html`: options 3/4 are
   `Notice`, not `Video`; default iframe is protocol-relative OK.RU.
6. `download_links_are_extracted_separately` — `episode_download_links.html`: at least one
   `vikingfile.com/f/…` and one `transfernow.net/dl/…` link from `.soraurlx`/`.iconx`.
7. `hiatus_page_has_no_player_and_a_specific_error` — `episode_hiatus_no_player.html`: mirrors empty,
   default players empty, `episodedl` true, no download links → "announcement/hiatus" error, not the generic one.
8. `two_iframes_both_become_candidates` — `episode_two_iframes.html`: default Dailymotion + in-DOM Rumble
   both present; dedupe keeps one Dailymotion candidate.
9. `parse_episode_label_decision_table` — inline assertions for all 12 rows of §5, including
   `Full✅(Good Sub)(4K)` → local `None`, `is_compilation=true` (regression for the `4K → 4` bug).
10. `series_long_page_has_no_episode_pagination` — `series_long_314_episodes.html`: 314 rows,
    labels include `539to540`, `525~527`, `486~490-Part1/2`, no `Next` inside `eplister`.
11. `filters_and_pagination_urls_are_distinct` — `catalog_filters_and_next.html` +
    `catalog_filtered_page2.html`: body next links `?page=2` and `?page=3&status=ongoing`; assert card sets
    from the two pages do not intersect; `has_next_page` true on both.
12. `search_pagg_pagination` — `search_page1.html` + `search_pagg2.html`: next link
    `/pagg/2/?s=a` / `/pagg/3/?s=a`; card sets disjoint; `?s=…&page=2` must not be generated.

Do not add a parser test that assumes `data-index` is always present or that decoded option payloads
always contain `<iframe>` — both are violated by the captured pages.

## 9. Fixture index

Full pages are in `src-tauri/tests/fixtures/donghuastream/` with a generated `README.md` containing the
exact URL and capture timestamp for each. Summary:

| File | Demonstrates |
|---|---|
| `episode_all_mirrors.html` | 4-option mirror select, default Dailymotion, protocol-relative OK.RU, `itemprop` label |
| `episode_streamplay_default_dailymotion_mirror.html` | dead default + usable Dailymotion mirror; `37 [113]` |
| `episode_streamplay_only.html` | Streamplay-only page |
| `episode_base64_text_options.html` | base64 options that decode to notice text; OK.RU default |
| `episode_download_links.html` | `.mctnx/.soraurlx` + `.iconx` download links with normal mirrors |
| `episode_hiatus_no_player.html` | `episodedl` announcement, no player, no links |
| `episode_two_iframes.html` | default lazy iframe + second real Rumble iframe |
| `episode_range_part_label.html` | `486~490-Part2` label and `-episode-486490-part2-` URL |
| `series_long_314_episodes.html` | 314 rows, range/part labels, no episode pagination |
| `series_movie_parts_full.html` | `Full`, `Part1..4`, `-part1` and `-full-movie` URLs |
| `series_empty_episodes.html` | empty `eplister` |
| `catalog_filters_and_next.html` | full filter form, body `?page=2` next link |
| `catalog_filtered_page2.html` | filtered pagination preserving `status=ongoing` |
| `search_page1.html`, `search_pagg2.html` | `/pagg/N/?s=a` search pagination |

## 10. Open questions

- Should the UI expose ranked mirrors ("Alternative servers") and let the user pick, or silently try each
  until one works? Silent switching keeps the archive id stable but hides dead mirrors.
- Rumble: probe embed status at resolve time (extra HTTP call per candidate) or let yt-dlp fail on 410 and
  advance to the next candidate? The latter is cheaper and matches the retry-budget rule.
- OK.RU: live `yt-dlp --simulate` errored with the installed 2026.08.19 build. Is that a transient site
  change or an extractor regression? Rank below Dailymotion until confirmed.
- Is a range (`NtoM`, `N~M`) one downloadable episode or should it expand into N items? Current site serves
  one video per range page; the app should treat it as one item with `is_compilation=true`.
- `season`/`studio`/`sub` need frontend model changes; is `kind` (`type`) kept as-is or renamed?
- `x19jsm`/`xir9c`/`xjrzt` are player configs from different Dailymotion accounts. Do they differ in
  ads/geo restrictions enough to warrant preferring one in playback? Not established by these probes.
- The sister domain `donghuastream.co.in` now redirects to an unrelated site; no replacement fallback
  source was found on the pages (no Telegram links, no other resolvers). Keep the YouTube-based
  `streamplay.rs` fallback, but do not expect it to discover in-page mirrors.
