# animecube.live source decision

Status: research complete 2026-12-06. Evidence: `research/animecube/FINDINGS.md` and
`research/animecube/evidence/` (raw captures + `fetch_log.jsonl` + decrypted payloads).
This supersedes the anonymous-access note in `sources/animecube_live/resolver.rs` (2026-11-28:
`/api/watch/<code>/sources` → 403). With the `X-Obf` header that the public client sends, the same
endpoint answers 200.

## Catalog

- `GET /api/catalog` is public JSON (no auth): `{success, data:{items[], releaseId, ownerKey, checkedAt,
  expiresAt}}`. One capture had 61 items; `ownerKey` was `"guest"`.
- Item shape is rich enough for the whole browse UI: `animeCode`, `title`, `aliases`, images/assets,
  `classification` (world/themes/genres/animation), `status`, `cardKind`, `year`, `releaseDate`,
  `availableEpisodeCount`, `updateDays`/`updateTime`, `latestQuality`, `latestEpisodeDisplay`,
  `primaryWatchEpisodeCode`, `latestWatchEpisodeCode`, `hasEpisodes`.
- `GET /api/search?q=` is public and returns the same item shape under `data.items`.
- `/catalog` renders the full list plus client-side filter chips (`All Anime`, `New Releases`,
  `Watch History`, `Coming Soon`, `Airing`, `Completed`) and a search box. No server pagination or
  server filtering was observed: one response carries the whole catalog.

**Tsuki:** use `/api/catalog` as the Explore/Home source and `/api/search` for search. Do not scrape
`/catalog` HTML. Filter locally from `status`, `classification`, `year`, `cardKind`.

## Series

- `GET /title/<animeCode>` is HTML metadata only: title, year, status, synopsis, genres, studios,
  author, release date, broadcast info.
- There is no episode list or download link on the series page. Episodes come from the watch context.
- `GET /api/watch/<episodeCode>/context` is public JSON and carries both the series (`anime`,
  `libraryCard`) and the episode tree (`episodeGroups`, `episodeTabs`, `currentEpisodeCode`,
  `relatedContent`, `playbackTiming`).

**Tsuki:** parse `/title/...` only for fields missing from the catalog, and use the context endpoint
for the series detail page and episode list. `episodeTabs` distinguishes series episodes from movies;
`episodeGroups` keeps the site's grouping/order.

## Episode and playback

- Episode identity is the 7-char public `episodeCode` (e.g. `kkmeusy`), not a numeric id.
- Each context episode has `number`, `numberLabel`, `title`, `publishedAt`, `contentKind`,
  `downloadPresence` and `downloadPresenceAuthCacheKey`. For a guest, `downloadPresence` was
  `{hasAvailable:false}` and the cache key `"guest"`.
- `GET /api/watch/<code>/downloads` is public but returns `downloads: []` and
  `capability.accessState: "unavailable"` for a guest. The site's own download feature is not usable
  anonymously. `download-presence` closed the connection in the capture (unverified).
- Playback resolution is client-assembled: `GET /api/watch/<code>/sources[?v=<seasonVersion>]` with
  `Accept: application/json` and `X-Obf: <32 lowercase hex>`.
  - `X-Obf` is 16 random bytes hex-encoded by the client.
  - Without `X-Obf`: 406 `validation.bad_request`.
  - With `X-Obf`: 200 `{success:true, data:{d:"<base64>"}}`.
  - The body is AES-GCM with key `SHA-256(X-Obf)` (12-byte IV prefix). This is obfuscation, not
    authentication; the client can always decrypt its own response.
- Decrypted source objects: `{platform, videoId, privateId?, quality, inactive?,
  supersededByVideoId?, playbackMetadata?}`. Wire platforms are `internal` (Anex), `dailymotion`,
  `rumble`.
- Both sampled episodes (`kkmeusy`, `s6r36wj`) returned only a Dailymotion 4K source, e.g.
  `{platform:"dailymotion", videoId:"x9oo4ca", privateId:"k2zx20Zcy5kECWDDfzc"}`. No internal source,
  no `playbackCapabilityToken`, no `playbackPublic`.
- The internal Anex player is entitlement-gated (`anexEnabled`, `anexMaxQuality`) and uses
  `/api/anex/sessions/complete|suspend` with a `playSessionId`. We did not attempt to obtain it.

**Tsuki:** resolve downloads through `/sources`, decrypt in Rust (`sha2` + `aes-gcm`), and map
`dailymotion` to `https://www.dailymotion.com/video/<videoId>` for yt-dlp. Keep `rumble` mapping
behind the same enum but untested. Never persist resolved sources: fetch at play/download time
(`cacheGrant` was null; the site's own cache TTL is short). Do not implement Anex internal playback
or the site download capability.

## Media IDs

- Series: `animeCode` (`s45n2a5c7x`).
- Episode: `episodeCode` (`kkmeusy`).
- Current `media_ids::extract_video_id` hashes the whole watch URL into `ac-<digest>`, so the same
  episode changes id when the URL gains a query string. Prefer `ac-<episodeCode>` (or
  `ac-<animeCode>-<episodeCode>`) for stable dedup and archive tags. Keep the `ac-` prefix so
  `archive_tag_for_id` stays `"animecube"`.
- The library should store the stable page URL (`/watch/<episodeCode>`), never the resolved
  Dailymotion URL.

## Risks

- **Obfuscation churn.** The endpoint contract is string-obfuscated and the payload encryption is a
  client-side scheme. It can change without notice; keep the parser pure and fixture-tested.
- **`X-Obf` may tighten.** Today any 32-hex value works and the response is encrypted with it. If the
  server later binds it to a session or a proof-of-work, anonymous resolution breaks.
- **`privateId` semantics unknown.** We did not verify whether Dailymotion needs it (private/unlisted
  videos) or whether the plain video URL is sufficient. Test with yt-dlp before shipping.
- **Dailymotion availability.** Geo/age/embed restrictions and takedowns can make a source fail even
  when the API returns it; surface a copyable error and fall back to the next source.
- **Internal sources are gated.** Anex quality/sources require entitlements; do not promise them.
- **Cloudflare.** Requests need a browser-like UA and the `X-Obf` header; the shared `fetch_text`
  already handles UA/headers. Keep the 1 s+ politeness gap in research, and use the existing cache in
  the app.
- **No Rumble observed.** The schema supports it; do not claim it works until captured.

## Verdict

Implement **browsing** fully: catalog, search, series metadata and watch context are public JSON with
a stable, documented shape. Implement **downloading** by resolving `/sources` with `X-Obf`,
decrypting the envelope, and handing Dailymotion video ids to yt-dlp; store only stable ids/page URLs.
Do **not** implement the site's download capability or the Anex internal player for guests. Treat the
source as medium-risk because of the obfuscation layer, but high-value because the catalog and episode
tree are clean JSON.
