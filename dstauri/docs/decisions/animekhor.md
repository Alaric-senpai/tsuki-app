# AnimeKhor as an Explore source

Research record, branch `research`, 2026-12-03/04. AnimeKhor (`animekhor.org`)
is **already implemented** (`sources/animekhor/`, registered in `explore.rs`);
this document records what the live site actually does, confirms the existing
parser against it, and lists the gaps worth closing. Nothing here ships until
the follow-ups are implemented behind the usual gates.

Evidence: 36 rate-limited requests logged in
`research/animekhor/evidence/fetch_log.jsonl`, curated captures alongside it,
extraction scripts in `research/animekhor/scripts/`. Every claim below cites a
capture. Anything not verified is marked as such rather than guessed.

## Verdict

**Keep the source; do not rewrite it.** The live markup matches what
`sources/animekhor/browse.rs` already parses, and the resolver reuses the
DonghuaStream mirror machinery, which already understands this site's
`select.mirror` payloads. Three concrete gaps are worth fixing:

1. `catalog_url` ignores `order`, `status` and `kind`, which `CatalogQuery`
   already carries and the site already accepts.
2. `sub` and `studio` filters exist on the site but have no plumbing (the
   `CatalogExtras` pattern from DonghuaStream applies).
3. The six non-DonghuaStream mirror hosts are not named in `rank()`, and no
   fixture covers a range episode.

## 1. Catalog

Twenty cards per page (`evidence/catalog_page1.html`).

```
article.bs[itemtype=CreativeWork]
  > div.bsx
    > a[itemprop=url][rel=<post id>][title=<series name>]
      > div.limit > div.typez   → type  ("Comic", …)
                  > div.epx     → status ("Ongoing", …)
                  > span.sb     → sub/dub ("Sub", …)
                  > img[itemprop=image] → poster (i*.wp.com CDN, ?resize=247,350)
      > div.tt > h2[itemprop=headline] → title
```

- **Stable id:** the `rel` attribute on the card link is the WordPress post id
  (e.g. `47065`), and the canonical series URL is
  `https://animekhor.org/anime/<slug>/`.
- **Pagination:** a `a.r` "Next" link carrying `?page=N`
  (`evidence/catalog_page1.html`). `/anime/page/2/` also answers, and
  `/anime/?page=2` returns the same grid (both in `fetch_log.jsonl`).
- **Filters** are plain GET parameters on `/anime/`:

| Parameter | Values observed | Maps onto |
|---|---|---|
| `status` | `completed`, `ongoing` | `CatalogQuery.status` |
| `type` | `comic`, … | `CatalogQuery.kind` |
| `order` | `popular`, … | `CatalogQuery.order` |
| `sub` | `dub` | `CatalogExtras.sub` (no plumbing yet) |
| `genre[]` | `action`, … | genre browse uses `/genres/<slug>/` |
| `studio[]` | `a-1-pictures`, … | `CatalogExtras.studio` (no plumbing yet) |

- **Search:** `/?s=<terms>`, paged as `/page/<n>/?s=<terms>`. Results reuse the
  same card markup (`fetch_log.jsonl` entries for `?s=immortal` and
  `/page/2/?s=immortal`).
- **Genre browse** is a separate path, `/genres/<slug>/` and
  `/genres/<slug>/page/<n>/` (`evidence/genre_action.html`,
  `genre_action_page2.html`).

Current code emits only search, genre and page; `status`, `type` and `order`
are dropped on the floor. That is the cheapest real improvement here.

## 2. Series page

`evidence/series_renegade_immortal.html`:

- A `.spe` fact block with labelled spans: **Status, Network, Studio, Released,
  Duration, Country, Type, Episodes**, plus `Posted by`, `Released on` and
  `Updated on` (`<time datetime=…>`).
- `.eplister` with a header row (`eph-num` / `eph-title` / `eph-date`) and one
  `<li data-index="N">` per episode, newest first:

```html
<li data-index="0"><a href="https://animekhor.org/renegade-immortal-episode-169-…/">
  <div class="epl-num">169</div>
  <div class="epl-title">Episode 169</div>
  <div class="epl-date">November 29, 2026</div>
</a></li>
```

167 rows on the captured series. The episode link is the stable page URL that
the library stores; the resolved media URL is never persisted.

## 3. Episode page and mirrors

`evidence/episode_111.html`, `episode_168.html`, `episode_range_226_252.html`.

- `<meta itemprop="episodeNumber" content="111">` gives the number; the `<h1>`
  carries the full title.
- `select.mirror` holds **nine or ten video servers** plus a "Select Video Server"
  placeholder. Each option value is a base64 iframe snippet, exactly like
  DonghuaStream, so the shared resolver already decodes them:

| # | Label | Host |
|---|---|---|
| 1 | VidPlayer [MULTI SUB] | `geo.dailymotion.com` |
| 2 | ok.ru《Ads Free》 [ENGLISH] | `ok.ru` |
| 3 | ok.ru … (backup / cut) | `ok.ru` |
| 4 | RumblePlayer [ENGLISH] | `rumble.com` |
| 5 | DPlayer [ENGLISH] | `play.d.tube` |
| 6 | FSPlayer [ENGLISH] — not always present | `filesunny-play.com` |
| 7 | Player [MULTI SUB] | `nuvorel.top` |
| 8 | DaraPlayer [MULTI SUB] | `vidara.to` |
| 9 | VGPlayer [MULTI SUB] | `bysekoze.com` |
| 10 | AbyssPlayer [MULTI SUB] | `player.abyssplayer.com` |

The inventory is stable across the three captures: same servers, same order,
with two variations — FSPlayer is missing from `episode_168.html` (nine
servers), and the second OK.RU entry is labelled "(backup)" on two captures and
"(cut)" on the range page. Only the video ids change. Ordering is stable, so the
site's own order is a usable default.

`rank()` in `sources/donghuastream/mod.rs` currently scores Dailymotion `0`,
OK.RU `1`, Rumble `2`, Streamplay `4`, everything else `3`. Hosts 5–10 therefore
land in the generic bucket: kept as fallbacks, never preferred. That is the
right conservative behaviour until someone measures which of them yt-dlp can
actually extract — **not verified** in this research.

## 4. Download links are not a playback source

Each episode also carries a `.mctnx` block with a "Download …" heading and two
links labelled `1080p` and `480p` (`evidence/episode_111.html`). Both point at
`https://adfly-vip.blogspot.com/#<base64>`, and the payload decodes to a
`https://mir.cr/<id>` page — a URL shortener in front of a multi-upload host.

That is a download-page redirect chain, not media: it needs the shortener's
interstitial resolved and the file host's own flow followed. It is correctly
outside the resolver's scope, and yt-dlp should not be pointed at it.

## 5. Media ids

`media_ids::extract_video_id` already maps an AnimeKhor page to
`ak-<16 hex>` — a SHA-1 prefix of the episode page URL
(`media_ids.rs`, `is_animekhor_host`). The library stores that page URL and
resolves it again at play/download time, so the id survives content changes but
**not a slug rename**: `…-episode-169-…` renamed upstream yields a new id and a
fresh download.

The only title-and-slug-independent key the site exposes is the series post id
in the catalog card's `rel` attribute, and it is not part of the episode URL.
Switching to `ak-<post id>-<episode>` would need the card id carried through the
series page, so it is recorded here as an option, not a recommendation — the
current scheme matches DonghuaStream and keeps `downloaded.txt` tags readable.

## 6. Range episodes

`evidence/episode_range_226_252.html` is one page for
`swallowed-star-season-2-episode-226-252-…`:

- `<meta itemprop="episodeNumber" content="226">`
- `<h1>` reads `… Episode 226 (252) …`

So the site publishes **one video per range page** and keeps two numbering
systems in the title (season numbering in parentheses). That matches the
existing `EpisodeLabel` decision (one episode, `is_compilation`), but no fixture
in the repo covers an AnimeKhor range page — the parse is unverified for this
shape.

## 7. The WordPress REST API is not a shortcut

`/wp-json/wp/v2/posts?type=anime&per_page=1` reports `x-wp-total: 31402`, so
posts are enumerable over REST. But `/wp-json/wp/v2/anime` and
`/wp-json/wp/v2/episodes` both return **404** (`fetch_log.jsonl`): the anime and
episode types have no REST collections, so episodes would still need the HTML
`eplister` (or post meta) parsed. Not cheaper than the catalog scrape, and the
REST responses are explicitly `no-cache` at the origin while the HTML is
edge-cached. **Keep scraping.**

## 8. Risks

- **Markup fragility.** Every field comes from class names (`bsx`, `epx`, `sb`,
  `epl-num`, `mctnx`). A theme change breaks parsing silently; the fixture tests
  in `browse.rs` are the guard.
- **Edge protection.** Responses come back `server: cloudflare` with a LiteSpeed
  origin; 36 sequential requests at a 1.05 s floor were fine, but bursty
  parallel fetching would likely be challenged.
- **Unknown hosts.** Six of the ten mirrors have no known yt-dlp extractor
  coverage, so they are fallbacks of unknown value.
- **Range pages.** One video for a range; do not expand into separate episodes
  unless the site does.

## 9. Next steps, smallest first

1. Emit `status`, `type` and `order` from `catalog_url` (values already sit in
   `CatalogQuery`); add fixture tests asserting the URLs.
2. Add `sub`/`studio` through the `CatalogExtras` pattern already used for
   DonghuaStream, and thread them through Explore.
3. Add an AnimeKhor range-episode fixture and a parse test, so the
   `226 (252)` shape cannot regress.
4. Only then consider naming hosts 5–10 in `rank()`, and only with measured
   evidence about which ones yt-dlp can extract.
