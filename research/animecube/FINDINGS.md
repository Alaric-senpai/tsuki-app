# animecube.live research findings

Captured 2026-12-06 with the repo fetcher `research/animecube/scripts/fetch.py` (desktop Chrome UA,
>=1.05 s between requests, 35 requests). Every body is in `research/animecube/evidence/raw/`; every
request is one line in `research/animecube/evidence/fetch_log.jsonl`. Decrypted payloads are in
`research/animecube/evidence/decoded/` (see its README for the decryption method).

Site: Next.js App Router behind Cloudflare. CSP allows `geo.dailymotion.com` and `rumble.com`
(`evidence/raw/200_89725ca9a8_animecube.live_watch_kkmeusy.html`).

## 1. Catalog

`GET https://animecube.live/api/catalog` → 200 JSON, no auth
(`evidence/raw/200_7a549ccef6_animecube.live_api_catalog.json`).

- Top-level `{success: true, data: {...}}`.
- `data` keys: `items`, `releaseId` (`rel_1796552840193_9e4c98470bbc`), `ownerKey` (`"guest"`),
  `checkedAt`, `expiresAt`.
- `items` has **61 entries** in this capture (the earlier note said 60; the list is live and changes).
- Item fields observed: `animeCode`, `title`, `aliases`, `coverImage`, `coverAsset`, `landscapeImage`,
  `landscapeAsset`, `classification` (`animation`, `world`, `themes`, `storyGenres`, …), `status`,
  `cardKind`, `libraryCompleteness`, `year`, `releaseDate`, `availableEpisodeCount`, `updateDays`,
  `updateTime`, `latestEpisodePublishedAt`, `latestQuality`, `latestEpisodeDisplay`,
  `primaryWatchEpisodeCode`, `latestWatchEpisodeCode`, `hasEpisodes`.
- Status distribution in this capture: 29 `season-completed`, 21 `ongoing`, 11 `completed`.
  `cardKind`: 56 `series`, 5 `movie`. All 61 have `hasEpisodes: true`. `latestQuality`: 59 `4K`, 2 `1080p`.
- Example: `s45n2a5c7x` = "Renegade Immortal", 2023, ongoing, `availableEpisodeCount: 64`,
  `primaryWatchEpisodeCode: "kkmeusy"`, `latestWatchEpisodeCode: "s6r36wj"`.

The `/catalog` HTML (`evidence/raw/200_baa8018d16_animecube.live_catalog.html`) renders all titles and
the filter chips `All Anime`, `New Releases`, `Watch History`, `Coming Soon`, `Airing`, `Completed`,
a `Search titles...` box, a `Filters` control and a trailing `Loading more anime…` sentinel. No
server-paginated catalog response was observed: the API returns the whole list and the UI filters
client-side. The HTML also lists every title, so filters are not server-side.

`GET /api/search?q=soul` → 200 JSON, no auth
(`evidence/raw/200_b7d3075598_animecube.live_api_search.json`): `data` keys `scope`, `releaseId`,
`checkedAt`, `unchanged`, `items`; one item, "Soul Land 2: The Peerless Tang Clan". Items use the same
shape as the catalog.

## 2. Series page

`GET /title/s45n2a5c7x` → 200 HTML
(`evidence/raw/200_ec1e290a88_animecube.live_title_s45n2a5c7x.html`).

The rendered text carries the title, year, `Airing`, `Series`, synopsis, genres (`Xianxia`,
`Cultivation`), `3D`, format, status, source (`Web Novel`), studios, author, release date and
broadcast info. There is **no episode list and no download link** on this page (the only
"Episode" occurrence is in the page `<title>`). Episodes live on the watch page/context endpoint.

## 3. Watch page and context endpoint

`GET /watch/kkmeusy` → 200 HTML
(`evidence/raw/200_89725ca9a8_animecube.live_watch_kkmeusy.html`). It is an RSC page that already
embeds the context payload (`episodeCode` appears 69 times, `downloadPresence` 130, `episodeGroups` 5).

`GET /api/watch/kkmeusy/context` → 200 JSON, no auth
(`evidence/raw/200_e078279d5a_animecube.live_api_watch_kkmeusy_context.json`):

- Top-level `{success, data}`; `data` keys: `anime`, `episodeGroups`, `episodeTabs`, `libraryCard`,
  `currentEpisodeCode`, `relatedContent`, `playbackTiming`.
- `anime`: `animeCode`, `title`, images/assets, `description`, `classification`, `status`, `cardKind`,
  `libraryCompleteness`, `year`, `releaseDate`, `availableEpisodeCount`, `totalEpisodes`,
  `broadcastEvents`, `broadcastDays`, `broadcastTime`.
- `episodeGroups`: 2 groups, the first holds 64 episodes. Each episode:
  `kind: "watch"`, `episodeCode`, `number`, `title`, `numberLabel`, `publishedAt`, `preview`,
  `ratingSubject`, `contentKind`, `downloadPresence` (for `kkmeusy`: `{hasAvailable: false}`),
  `downloadPresenceAuthCacheKey: "guest"`.
- `episodeTabs`: `Episodes` (`type: series`, numbering `continuous`) and `Movie` (`type: movie`),
  each carrying its own `episodeGroups`.
- `relatedContent: []`, `playbackTiming: {episodeSkipTimingByCode: {}}`.

The client code (`evidence/raw/200_c44f387fad_animecube.live__next_static_chunks_6670-a771e99be7b95fd7.js.js`,
module 86447) calls `/api/watch/<code>/context` with `credentials: "include"`, optional
`?from=<episodeCode>` continuation and an `X-Anime-Core-*` release header. The response carries
`X-Anime-Core-Release-Id`, `X-Anime-Core-State` and `X-Anime-Core-Version` (visible in
`fetch_log.jsonl` for the context request; the capture had `x-anime-core-state: ok`).

## 4. Episode list and download presence

- The episode list **is** `episodeGroups[].episodes[]` from the context endpoint.
- `downloadPresence` is per episode. For `kkmeusy` as a guest it is `{hasAvailable: false}` with
  `downloadPresenceAuthCacheKey: "guest"` (context capture above).
- `GET /api/watch/kkmeusy/downloads` → 200 JSON
  (`evidence/raw/200_6296b11fc7_animecube.live_api_watch_kkmeusy_downloads.json`):
  `downloads: []`, `capability.accessState: "unavailable"`, empty active/accessible/blocked lists.
  So the site's own download feature is not available to a guest.
- `GET /api/watch/kkmeusy/download-presence` was attempted and the origin closed the connection
  without a response (`status 0`, `evidence/raw/0_745a819ff2_animecube.live_api_watch_kkmeusy_download-presence.html`).
  Not verified beyond that.
- No direct episode file links were observed anywhere.

## 5. Playback resolution chain

### 5.1 The endpoint

The client source fetch is in chunk `6670` (same file as §3), modules `iZ`/`i5`/`i4`. Its strings are
obfuscated through a rotation table; decoding the table gives `"/api/watch/"` (index 305) and
`"/sources"` (index 363), plus `"X-Obf"` (312), `"Accept"` (317), `"application/json"` (317 value),
`"no-store"` (316). The request is:

```
GET /api/watch/<episodeCode>/sources[?v=<seasonVersion>]
Accept: application/json
X-Obf: <32 lowercase hex chars>
[tf.sx: <token>]   # only if playback-recovery state exists for this episode
```

`X-Obf` is `crypto.getRandomValues(new Uint8Array(16))` hex-encoded. `__debugReason=` is appended only
when `location.hostname` is `localhost`/`127.0.0.1`/`::1`, so it is irrelevant in production.

The optional `tf.sx` header comes from modules `26966` → `4973` → `38468` and reads the local
`anime-cube:playback-recovery:v3` record. A fresh guest has no such record, so the header is absent.

### 5.2 Verified request/response behaviour

- Without `X-Obf`: **406** `{"success":false,"error":{"code":"validation.bad_request","kind":"validation","retryable":false}}`
  (`evidence/raw/406_b5d51149b7_animecube.live_api_watch_kkmeusy_sources.json`).
- With `X-Obf: 0123456789abcdef0123456789abcdef`: **200**
  (`evidence/raw/200_1e6debc876_animecube.live_api_watch_kkmeusy_sources.json`), body
  `{success:true, data:{d:"<base64>"}}`.
- The body is AES-GCM encrypted with `SHA-256(X-Obf)` as the key (chunk `6670`, function `iB`; first
  12 bytes are the IV). Decrypting with the token used for the request yields
  `evidence/decoded/sources_kkmeusy.json`:
  `{releaseId, cacheGrant: null, sources: [{platform: "dailymotion", videoId: "x9oo4ca",
  quality: "4K", privateId: "k2zx20Zcy5kECWDDfzc"}], capability: {accessState: "available"},
  playbackPublic: null, playbackCapabilityToken: null, seasonVersion: "182ITppgbd8c"}`.
- A second episode (`s6r36wj`, the catalog's `latestWatchEpisodeCode`) returns the same shape with
  `dailymotion` `videoId: xc2ur5i`, `quality: 4K`, `privateId: k6icsqfvwHPoc8NqDl4`
  (`evidence/raw/200_160d8d17d4_animecube.live_api_watch_s6r36wj_sources.json` →
  `evidence/decoded/sources_s6r36wj.json`).

So the endpoint is reachable anonymously; `X-Obf` is required but is a client-generated value, and the
response is encrypted with that same value. This is obfuscation, not authentication.

### 5.3 Source object schema

From chunk `6670` (`iV`, `76072`) the source item is
`{platform: "internal"|"dailymotion"|"rumble", videoId, privateId?, quality, inactive?,
supersededByVideoId?, playbackMetadata?}`. The client maps the wire platform `"anex"` to `"internal"`.
`capability.accessState` is `"available"` or `"unavailable"`. `playbackPublic` describes the internal
Anex source (`bySource`, `activeAnexSourceKey`), and internal playback is gated by entitlements
(`anexEnabled`, `anexMaxQuality`, module 71926 in chunk `6670`). The internal session lifecycle calls
`/api/anex/sessions/complete` and `/api/anex/sessions/suspend` with a `playSessionId`
(chunk `1553`, `evidence/raw/200_bb73a79543_animecube.live__next_static_chunks_1553-fe873f674276f0cd.js.js`).

The two episodes captured returned only a Dailymotion source: no internal/Anex source and no playback
capability token. This is what the public site hands a guest browser for these episodes.

## 6. What works anonymously vs. what needs a session

Works with no cookies/account (verified):

- `/api/catalog`, `/api/search`, `/title/<animeCode>`, `/watch/<episodeCode>`,
  `/api/watch/<episodeCode>/context`, `/api/watch/<episodeCode>/sources` (with `X-Obf`),
  `/api/watch/<episodeCode>/downloads` (returns an empty, unavailable capability).

Requires a session / not available to guests (verified or clearly gated in code):

- The site's download capability (`downloads` → `capability.accessState: "unavailable"`).
- The internal Anex player and higher-quality/internal sources (`anexEnabled`/`anexMaxQuality`
  entitlement gates; `playbackPublic`/`playbackCapabilityToken` were `null` for the guest captures).
- `tf.sx` playback-recovery binding (absent for a fresh guest).

No login was attempted and no auth/paywall/DRM was bypassed.

## 7. Not verified

- How the client turns a Dailymotion `videoId`/`privateId` into an embed or stream URL. No embed URL
  builder was found in the fetched chunks; the Dailymotion player is loaded externally
  (`geo.dailymotion.com` is allowed by CSP).
- Whether Rumble sources are ever returned for these episodes (schema supports it; none observed).
- Whether any episode exposes an internal/Anex source to a guest (none observed in the two sampled).
- The `download-presence` endpoint's real response (connection closed).
- Anything behind login: account library, watch progress, entitlements, downloads, comments.
- Server pagination/filtering of the catalog (none observed; the full list arrives in one response).
