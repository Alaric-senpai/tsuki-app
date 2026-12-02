# DonghuaStream 1.1.5 fixtures

Captured 2026-12-01 with a desktop Chrome UA. Full responses as served (Cloudflare).

| File | URL | Captured | Demonstrates |
|---|---|---|---|
| `episode_all_mirrors.html` | https://donghuastream.org/against-the-sky-supreme-episode-539to540-subtitles/ | 2026-12-01T10:55:54+0300 | Full mirror select (4 options, data-index=1..4), default Dailymotion geo player, protocol-relative //ok.ru mirror, itemprop episodeNumber 539to540. |
| `episode_streamplay_default_dailymotion_mirror.html` | https://donghuastream.org/a-record-of-mortals-journey-to-immortality-season-3-episode-37-113-multiple-subtitles/ | 2026-12-01T10:56:18+0300 | Default iframe is dead Streamplay; a working Dailymotion mirror is present in the select. Label form '37 [113]'. |
| `episode_streamplay_only.html` | https://donghuastream.org/dubu-xiaoyao-episode-480-subtitles/ | 2026-12-01T10:59:09+0300 | Only one Streamplay mirror, no alternative; today's resolver must surface the Streamplay fallback error. |
| `episode_base64_text_options.html` | https://donghuastream.org/perfect-world-full-movie-ninefold-the-burning-sky-multiple-subtitles/ | 2026-12-01T11:18:29+0300 | Two <option value> payloads decode to plain announcement text (not an iframe); default ok.ru iframe; vikingfile download link. |
| `episode_download_links.html` | https://donghuastream.org/battle-through-the-heavens-movie-battle-of-the-two-emperors-part-3/ | 2026-12-01T11:18:22+0300 | Normal 4-mirror select plus '.mctnx .soraddlx .soraurlx' and '.iconx' download links (vikingfile, transfernow). |
| `episode_hiatus_no_player.html` | https://donghuastream.org/a-record-of-mortals-journey-to-immortality-season-4-episode-53-177-multiple-subtitles/ | 2026-12-01T11:22:21+0300 | Hiatus/announcement post: <div class="bixbox episodedl"> but no mirror select, no iframe, no download link. Label 'On Break'. |
| `episode_two_iframes.html` | https://donghuastream.org/renegade-immortal-episode-169-multiple-subtitles/ | 2026-12-01T10:56:43+0300 | Two real iframes in one page: lazy-loaded default Dailymotion plus an in-DOM Rumble embed; both also appear in the mirror select. |
| `episode_range_part_label.html` | https://donghuastream.org/against-the-sky-supreme-episode-486490-part2-subtitles/ | 2026-12-01T10:56:01+0300 | Number shape '486~490-Part2', URL /episode-486490-part2-/, 4 mirrors (no vikingfile option). |
| `series_long_314_episodes.html` | https://donghuastream.org/anime/against-the-sky-supreme/ | 2026-12-01T10:44:20+0300 | 314 episode rows on one page: 539to540, 525~527, 486~490-Part1/2, no episode-list pagination. |
| `series_movie_parts_full.html` | https://donghuastream.org/anime/perfect-world-movie-ninefold-the-burning-sky/ | 2026-12-01T11:17:37+0300 | Movie 'Full' and 'Part1..Part4' labels; '-part1' and '-full-movie' URL shapes; 'Full' label contains 4K digits. |
| `series_empty_episodes.html` | https://donghuastream.org/anime/ancient-vengeance/ | 2026-12-01T10:53:34+0300 | Series page with an empty <div class="eplister"><ul></ul> (no episodes). |
| `catalog_filters_and_next.html` | https://donghuastream.org/anime/ | 2026-12-01T10:44:22+0300 | Full filter form (23 genre[], 10 season[], 49 studio[], status/type/sub/order radios) and body next link href="?page=2". |
| `catalog_filtered_page2.html` | https://donghuastream.org/anime/?page=2&status=ongoing | 2026-12-01T10:44:30+0300 | ?page=2&status=ongoing: distinct cards and body next link href="?page=3&status=ongoing". |
| `search_page1.html` | https://donghuastream.org/?s=a | 2026-12-01T10:52:27+0300 | Search results with WordPress pagination: <a class="next page-numbers" href=".../pagg/2/?s=a">. |
| `search_pagg2.html` | https://donghuastream.org/pagg/2/?s=a | 2026-12-01T10:52:29+0300 | Search page 2 via /pagg/2/?s=a with distinct cards and a next link to /pagg/3/. |
