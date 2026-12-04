# AnimeKhor source research — journal

Branch: `research`. Nothing here ships until a decision doc lands in
`dstauri/docs/decisions/animekhor.md` and a source module is written behind the
usual gates.

## Goal

Decide whether AnimeKhor (`animekhor.org`) is a viable additional catalog +
playback source for Tsuki, and if so record the exact parse rules: catalog
URLs and filters, series page → episode list, episode page → playable
candidate, stable per-source media ids, and what has to be verified before
implementation.

## Method

- stdlib-only fetcher, one JSON line per request, ≥1.05 s between requests:
  `scripts/fetch.py`. Every body is saved by sha256 prefix and slug.
- 36 requests total, all logged in `evidence/fetch_log.jsonl` (URL, final URL,
  status, bytes, sha256, content type, full response headers, timestamp).
- Extraction helpers: `scripts/analyze.py` (catalog card / filter form /
  episode list / mirror payload), `scripts/meta.py`, `scripts/summary.py`,
  `scripts/ep.py`, `scripts/extract.py`, `scripts/urlfile.py`.
- Curated captures the doc cites live in `evidence/`; the full 3.5 MB raw set
  stayed out of git (every file is reproducible from the URL + sha256 in
  `fetch_log.jsonl`).

## What was captured (status 200 unless noted)

| Area | URLs |
|---|---|
| Catalog | `/anime/`, `/anime/page/2/`, `/anime/?page=2`, `/anime/?page=3` |
| Catalog filters | `?status=completed`, `?type=comic`, `?order=popular`, `?sub=dub`, `?genre[]=action`, `?studio[]=a-1-pictures`, `?page=2&status=ongoing` |
| Genre browse | `/genres/action/`, `/genres/action/page/2/` |
| Search | `/?s=immortal`, `/page/2/?s=immortal` |
| Series | `/anime/renegade-immortal/` |
| Episode | `/tales-of-herding-gods-episode-111-…/`, `/renegade-immortal-episode-168-…/`, `/swallowed-star-season-2-episode-226-252-…/` (range) |
| WP REST | `/wp-json/`, `/wp/v2/types`, `/wp/v2/taxonomies`, `/wp/v2/posts?per_page=1`, `/wp/v2/posts?type=anime&per_page=1` (31402 posts), `/wp/v2/search?search=immortal&per_page=5` |
| WP REST (404) | `/wp/v2/anime`, `/wp/v2/episodes` — the anime/episode types are **not** exposed as REST collections |
| Sitemaps | `/sitemap.xml`, `/anime-sitemap.xml` |

## Findings so far

- **Catalog is scrapeable.** Cards are `article.bs > .bsx > a[itemprop=url]`
  with `rel` = post id, `.typez` (type), `.epx` (status), `.sb` (sub/dub),
  `img[itemprop=image]` (poster), `h2[itemprop=headline]` (title).
  Pagination is a `a.r` "Next" link carrying `?page=N`.
- **Filters are plain GET parameters** on `/anime/`: `status`, `type`, `order`,
  `sub`, `genre[]`, `studio[]`. This maps onto `CatalogFilters` more directly
  than DonghuaStream's slug URLs.
- **Series page** carries a `.spe` fact block (status, network, studio, released,
  duration, country, type, episode count) plus `.eplister` rows of
  `.epl-num` / `.epl-title` / `.epl-date` — 167 rows on the captured series.
  Episode numbers are also in `<meta itemprop="episodeNumber">` on the episode
  page itself.
- **Episode page** exposes a `select.mirror` whose `<option>` values are base64
  iframe snippets, exactly like DonghuaStream. Decoded, the first option is a
  Dailymotion `geo.dailymotion.com/player/x1nsiq.html?video=…` embed. There are
  also `.mctnx` download-link blocks (`Episode 226` style headings).
- **Range episodes exist** (`Episode 226-252` on one page), so the
  `EpisodeLabel` decision table from the DonghuaStream work applies here too.
- **The WP REST API is a tempting catalog shortcut** (`/wp/v2/posts?type=anime`
  reports 31402 posts) but `anime` and `episodes` have no REST collections, so
  posts would still need HTML or meta parsing for episodes. Not obviously
  cheaper than the catalog scrape; keep scraping, revisit only if the card
  markup changes.

## Outcome

Analysis finished: `dstauri/docs/decisions/animekhor.md` records the verified
parse rules, the nine-or-ten mirror inventory, the adfly→mir.cr download dead
end, the range-episode shape, and the WP REST finding. Verdict: keep the
existing module, close three gaps (emit `status`/`type`/`order`, plumb
`sub`/`studio`, add a range-episode fixture).

Still open, and deliberately not guessed:

- Which of the six non-DonghuaStream mirror hosts yt-dlp can actually extract
  (no measurements taken; they stay in the generic rank bucket).
- Whether the site ever splits a range page into per-episode videos.
- Any Cloudflare challenge behaviour under parallel load (only sequential,
  1.05 s-spaced requests were made).