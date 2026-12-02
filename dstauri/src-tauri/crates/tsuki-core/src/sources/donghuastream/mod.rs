//! DonghuaStream episode resolver.
//!
//! Ported from `DonghuaStreamSource.resolve()` in the legacy `sources.py`.
//! The site offers several players per episode: a default `<iframe>`/`<video>`
//! tag, a `<select class="mirror">` whose options are base64-encoded iframe
//! snippets, and sometimes download links. The resolver collects every usable
//! target, ranks them for yt-dlp and returns the best one; callers can walk the
//! whole list via [`resolve_all`] if the first target turns out to be dead.
//!
//! Resolved URLs are transient and are never persisted — the stable page URL
//! supplies the archive `video_id`.
//!
//! Browsing (search, trending, genres, series pages) lives in [`browse`].

pub mod browse;

use std::collections::HashSet;
use std::sync::OnceLock;

use base64::Engine;
use regex::Regex;
use url::Url;

use crate::error::AppError;
use crate::media_ids;

use super::{DONGHUASTREAM_BASE, ResolvedMedia, absolute_media_url, is_hls_url};

pub const SOURCE_KEY: &str = "donghuastream";

fn iframe_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)<iframe[^>]*>").expect("the iframe pattern is valid"))
}

fn media_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)<(?:video|source)[^>]*>").expect("the media tag pattern is valid")
    })
}

fn h1_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<h1[^>]*>(.*?)</h1>").expect("the h1 pattern is valid"))
}

fn title_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("the title pattern is valid")
    })
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<[^>]+>").expect("the tag pattern is valid"))
}

fn dailymotion_path_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"/(?:embed/)?video/([0-9A-Za-z]+)").expect("the Dailymotion pattern is valid")
    })
}

fn title_separator_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+[|–-]\s+").expect("the title separator pattern is valid"))
}

fn whitespace_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").expect("the whitespace pattern is valid"))
}

fn comment_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").expect("the comment pattern is valid"))
}

/// `(?is)<select[^>]*class="mirror"[^>]*>(.*?)</select>`. The onChange
/// attribute is deliberately not required: sites change it without notice.
fn mirror_select_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<select[^>]*class\s*=\s*["']mirror["'][^>]*>(.*?)</select>"#)
            .expect("the mirror select pattern is valid")
    })
}

fn mirror_option_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<option\s+value\s*=\s*(?:"([^"]*)"|'([^']*)')([^>]*)>(.*?)</option>"#)
            .expect("the mirror option pattern is valid")
    })
}

fn data_index_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?i)data-index\s*=\s*["']?(\d+)"#).expect("the data-index pattern is valid")
    })
}

fn itemprop_label_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<meta[^>]*itemprop\s*=\s*["']episodeNumber["'][^>]*>"#)
            .expect("the episodeNumber pattern is valid")
    })
}

fn episodedl_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<div[^>]*class\s*=\s*["'][^"']*\bepisodedl\b[^"']*["']"#)
            .expect("the episodedl pattern is valid")
    })
}

fn soraurlx_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<div[^>]*class\s*=\s*["'][^"']*\bsoraurlx\b[^"']*["'][^>]*>(.*?)</div>"#)
            .expect("the soraurlx pattern is valid")
    })
}

fn anchor_href_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<a\s+href\s*=\s*(?:"([^"]*)"|'([^']*)')[^>]*>(.*?)</a>"#)
            .expect("the anchor pattern is valid")
    })
}

fn okru_id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)ok\.ru/(?:videoembed|video)/([0-9A-Za-z_-]+)")
            .expect("the OK.RU pattern is valid")
    })
}

/// Drop HTML comments so commented-out players or markup cannot be picked up.
fn strip_comments(html: &str) -> String {
    comment_re().replace_all(html, " ").into_owned()
}

/// Read one attribute value from a single tag, unescaped and trimmed.
/// Sites mix `attr="value"` and `attr='value'`; both forms must be recognised.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let pattern = format!(
        r#"(?i){}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
        regex::escape(name)
    );
    let regex = Regex::new(&pattern).ok()?;
    let captures = regex.captures(tag)?;
    let value = captures.get(1).or_else(|| captures.get(2))?.as_str();
    Some(decode_entities(value).trim().to_string())
}

/// Decode the handful of HTML entities the site actually emits.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        let tail = &rest[position..];
        match tail.find(';').filter(|end| *end <= 10) {
            Some(end) => {
                let entity = &tail[1..end];
                match entity_char(entity) {
                    Some(character) => {
                        out.push(character);
                        rest = &tail[end + 1..];
                    }
                    None => {
                        out.push('&');
                        rest = &tail[1..];
                    }
                }
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity_char(entity: &str) -> Option<char> {
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => {
            let code = if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                let decimal = entity.strip_prefix('#')?;
                decimal.parse::<u32>().ok()?
            };
            char::from_u32(code)
        }
    }
}

/// Strip tags, decode entities and collapse whitespace.
fn text_of(html: &str) -> String {
    let without_tags = tag_re().replace_all(html, " ");
    let decoded = decode_entities(&without_tags);
    whitespace_re()
        .replace_all(&decoded, " ")
        .trim()
        .to_string()
}

/// Normalise an episode URL onto the DonghuaStream host.
pub fn episode_url(raw: &str) -> String {
    let text = raw.trim();
    let Ok(parsed) = Url::parse(text) else {
        return text.to_string();
    };
    let mut path = parsed.path().to_string();
    if path.is_empty() {
        path.push('/');
    }
    format!("{DONGHUASTREAM_BASE}{path}")
}

/// Turn a Dailymotion embed/short link into a canonical video URL.
///
/// The `x19jsm`/`xir9c`/`xjrzt` part of a geo-player URL is a *player* id, not
/// a video id. Only the `video=` query parameter is stable, so that is the
/// only thing extracted here.
pub fn dailymotion_direct(raw: &str) -> Option<String> {
    let parsed = Url::parse(raw.trim()).ok()?;
    let host = parsed.host_str()?.to_lowercase();

    if host.ends_with("dailymotion.com") {
        if let Some((_, video)) = parsed.query_pairs().find(|(key, _)| key == "video") {
            let video = video.trim();
            if !video.is_empty() {
                return Some(format!("https://www.dailymotion.com/video/{video}"));
            }
        }
        if let Some(captures) = dailymotion_path_re().captures(parsed.path()) {
            return Some(format!(
                "https://www.dailymotion.com/video/{}",
                &captures[1]
            ));
        }
    }

    if host == "dai.ly" {
        let video = parsed.path().trim_matches('/').split('/').next()?;
        if !video.is_empty() {
            return Some(format!("https://www.dailymotion.com/video/{video}"));
        }
    }

    None
}

/// Every player URL the page embeds in ordinary `<iframe>`/`<video>` markup,
/// in document order. `data-litespeed-src` wins over `src` because the site's
/// lazy-loaded iframes use `src="about:blank"` as a placeholder.
pub fn players(html: &str) -> Vec<String> {
    let mut found = Vec::new();

    for tag in iframe_tag_re().find_iter(html).map(|m| m.as_str()) {
        for name in ["data-litespeed-src", "data-src", "src"] {
            let Some(value) = attribute(tag, name) else {
                continue;
            };
            if !value.is_empty() && value != "about:blank" {
                found.push(absolute_media_url(&value));
                break;
            }
        }
    }

    for tag in media_tag_re().find_iter(html).map(|m| m.as_str()) {
        if let Some(value) = attribute(tag, "src")
            && !value.is_empty()
            && value != "about:blank"
        {
            found.push(absolute_media_url(&value));
        }
    }

    found
}

/// What one `<option value="…">` in the mirror select contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MirrorKind {
    /// Decoded to an iframe with a usable media URL.
    Video,
    /// Decoded to plain text (an announcement), not a playable target.
    /// The decoded text is stored in [`Mirror::url`].
    Notice,
}

/// One entry from `<select class="mirror" name="mirror">`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    /// Absolute media/embed URL for [`MirrorKind::Video`]; decoded notice text
    /// for [`MirrorKind::Notice`].
    pub url: String,
    pub label: String,
    /// `data-index`, when present. Display order only — never assume it is
    /// contiguous or that it exists.
    pub index: Option<u32>,
    pub kind: MirrorKind,
}

/// Base64 values in the wild are sometimes unpadded (29 of 125 captured).
/// Strip whitespace and normalize padding before decoding; reject impossible
/// lengths so a malformed option never becomes a junk candidate.
fn decode_base64(raw: &str) -> Option<String> {
    let compact: String = raw.chars().filter(|ch| !ch.is_whitespace()).collect();
    let core = compact.trim_end_matches('=');
    if core.is_empty() || core.len() % 4 == 1 {
        return None;
    }
    let mut padded = core.to_string();
    while !padded.len().is_multiple_of(4) {
        padded.push('=');
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(padded.as_bytes())
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Pull an iframe `src` out of a decoded option payload. Some options wrap the
/// iframe in a `<div itemscope …>`; labels are unreliable, so only the decoded
/// URL is used to identify the host.
fn iframe_url_from_payload(payload: &str) -> Option<String> {
    for tag in iframe_tag_re()
        .find_iter(payload)
        .map(|found| found.as_str())
    {
        for name in ["src", "data-src", "data-litespeed-src"] {
            if let Some(value) = attribute(tag, name)
                && !value.is_empty()
                && value != "about:blank"
            {
                return Some(absolute_media_url(&value));
            }
        }
    }
    None
}

/// Parse the base64 mirror select into structured entries. Pure function over
/// the page HTML; no network access and no persistence.
pub fn mirrors(html: &str) -> Vec<Mirror> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let Some(select) = mirror_select_re().captures(html) else {
        return found;
    };

    for option in mirror_option_re().captures_iter(&select[1]) {
        let encoded = option
            .get(1)
            .or_else(|| option.get(2))
            .map(|found| found.as_str())
            .unwrap_or("");
        if encoded.trim().is_empty() {
            continue;
        }
        // Groups 1/2 are the two quoting styles; 3 and 4 always participate.
        let attrs = option.get(3).map(|found| found.as_str()).unwrap_or("");
        let label = option
            .get(4)
            .map(|found| text_of(found.as_str()))
            .unwrap_or_default();
        let index = data_index_re()
            .captures(attrs)
            .and_then(|found| found.get(1))
            .and_then(|found| found.as_str().parse::<u32>().ok());
        let Some(decoded) = decode_base64(encoded) else {
            continue;
        };
        let (kind, url) = match iframe_url_from_payload(&decoded) {
            Some(url) => (MirrorKind::Video, url),
            None => (MirrorKind::Notice, decoded.trim().to_string()),
        };
        // Only videos are candidates: identical notice texts are harmless and
        // are kept so callers can show every announcement the site posted.
        if kind == MirrorKind::Video && !seen.insert(url.clone()) {
            continue;
        }
        found.push(Mirror {
            url,
            label,
            index,
            kind,
        });
    }

    found
}

/// A labelled direct-download link found outside the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadLink {
    pub url: String,
    pub label: String,
}

fn is_download_href(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('<') || trimmed.starts_with('#') {
        return false;
    }
    trimmed.starts_with("http://") || trimmed.starts_with("https://") || trimmed.starts_with("//")
}

/// Extract `.soraurlx` and `.iconx` download links, ignoring the social/share
/// anchors that live in the same `.episodedl` block.
pub fn download_links(html: &str) -> Vec<DownloadLink> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();

    let mut add = |block: &str| {
        for anchor in anchor_href_re().captures_iter(block) {
            let raw = anchor
                .get(1)
                .or_else(|| anchor.get(2))
                .map(|found| found.as_str())
                .unwrap_or("");
            let url = absolute_media_url(raw);
            if !is_download_href(raw) || !seen.insert(url.clone()) {
                continue;
            }
            found.push(DownloadLink {
                url,
                label: text_of(&anchor[3]),
            });
        }
    };

    for block in soraurlx_re().captures_iter(html) {
        add(&block[1]);
    }
    // `.iconx` holds the player's quick-download anchor. Its block is followed
    // by the announcement/movie sections, so stop at the next major section:
    // grabbing a fixed window used to pick up the whole site navigation.
    if let Some(start) = html.find("class=\"iconx\"") {
        let tail = &html[start..];
        let end = [
            "class=\"announ\"",
            "class=\"mctnx\"",
            "class=\"bixbox\"",
            "class=\"single-info\"",
        ]
        .iter()
        .filter_map(|marker| tail.find(marker))
        .min()
        .unwrap_or(tail.len().min(2000));
        add(&tail[..end]);
    }

    found
}

/// The authoritative label on an episode page, when the site provided one.
/// Series pages use `.epl-num` instead; this is for single-episode pages.
pub fn itemprop_label(html: &str) -> Option<String> {
    let tag = itemprop_label_re().find(html)?;
    let content = attribute(tag.as_str(), "content")?;
    let text = text_of(&content);
    if text.is_empty() { None } else { Some(text) }
}

/// True when the page has an `episodedl` block (announcements and download
/// posts both use it).
pub fn has_episodedl(html: &str) -> bool {
    episodedl_re().is_match(html)
}

/// What an episode page actually offers.
///
/// The site reuses the `episodedl` block for three different things: a normal
/// player page, a download-only post (`.soraurlx`/`.iconx` file-host links) and
/// a hiatus/announcement post with no video and no links. They used to share
/// one generic "no playable video" error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageState {
    /// A default player or a video mirror exists.
    Playable,
    /// No embedded player, but file-host download links exist.
    DownloadOnly,
    /// An `episodedl` announcement (hiatus, delay) with nothing to play.
    Announcement,
    /// No player, no download block: the layout probably changed.
    Unknown,
}

/// Classify an episode page without touching the network.
pub fn page_state(html: &str) -> PageState {
    let stripped = strip_comments(html);
    let html = stripped.as_str();
    let has_mirror = mirrors(html)
        .iter()
        .any(|mirror| mirror.kind == MirrorKind::Video);
    if has_mirror || !players(html).is_empty() {
        PageState::Playable
    } else if !download_links(html).is_empty() {
        PageState::DownloadOnly
    } else if has_episodedl(html) {
        PageState::Announcement
    } else {
        PageState::Unknown
    }
}

/// Canonical target handed to yt-dlp plus the detected platform.
fn canonical_target(raw: &str) -> (String, String) {
    if let Some(direct) = dailymotion_direct(raw) {
        return (direct, "dailymotion".to_string());
    }
    let absolute = absolute_media_url(raw);
    if let Some(captures) = okru_id_re().captures(&absolute) {
        return (
            format!("https://ok.ru/video/{}", &captures[1]),
            "okru".to_string(),
        );
    }
    if super::streamplay::is_streamplay_media(&absolute) {
        return (absolute, "streamplay".to_string());
    }
    let host = Url::parse(&absolute)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
        .unwrap_or_default();
    if host == "rumble.com" || host.ends_with(".rumble.com") {
        return (absolute, "rumble".to_string());
    }
    (absolute, String::new())
}

/// Download rank for yt-dlp. Dailymotion has a working extractor; OK.RU's
/// extractor exists but is less reliable; Rumble embeds rot often (4/5 probed
/// returned 410). Streamplay has no extractor at all and goes last.
fn rank(url: &str) -> u8 {
    let host = Url::parse(url.trim())
        .ok()
        .and_then(|parsed| parsed.host_str().map(str::to_lowercase))
        .unwrap_or_default();
    if host.ends_with("dailymotion.com") || host == "dai.ly" {
        0
    } else if host == "ok.ru" || host.ends_with(".ok.ru") {
        1
    } else if host == "rumble.com" || host.ends_with(".rumble.com") {
        2
    } else if super::streamplay::is_streamplay_media(url) {
        4
    } else {
        3
    }
}

fn is_direct_file(url: &str) -> bool {
    let path = Url::parse(url)
        .map(|parsed| parsed.path().to_lowercase())
        .unwrap_or_default();
    path.ends_with(".mp4") || path.ends_with(".m3u8") || path.ends_with(".webm")
}

/// Choose the best playable URL from a list of player URLs. Kept for callers
/// that only have bare URLs; [`resolve_candidates`] is the richer API.
pub fn pick_direct(players: &[String]) -> Option<String> {
    for player in players {
        if let Some(direct) = dailymotion_direct(player) {
            return Some(direct);
        }
    }
    for player in players {
        if is_direct_file(player) {
            return Some(absolute_media_url(player));
        }
    }
    let mut usable: Vec<&String> = players
        .iter()
        .filter(|player| !super::streamplay::is_streamplay_media(player))
        .collect();
    usable.sort_by_key(|player| rank(player));
    usable
        .first()
        .map(|player| absolute_media_url(player))
        .or_else(|| players.first().map(|player| absolute_media_url(player)))
}

fn no_candidates_error(html: &str, page_url: &str) -> AppError {
    match page_state(html) {
        PageState::DownloadOnly => AppError::source_with(
            "DonghuaStream only lists file-host download links for this episode, with no embedded player. Open the episode page in your browser to download it.",
            format!("{page_url}: episodedl block with download links but no playable target"),
        ),
        PageState::Announcement => AppError::source_with(
            "DonghuaStream has not posted a video for this episode yet (an announcement or hiatus). Try another source or check back later.",
            format!("{page_url}: episodedl block with no player, mirror or download link"),
        ),
        _ => AppError::source_with(
            "DonghuaStream did not expose a playable video or download link on this episode page. Try another source.",
            format!("{page_url}: no iframe, mirror select or download link found"),
        ),
    }
}

/// Build every playable target for one episode page, ranked for yt-dlp.
///
/// Ordering: the ordinary iframe first when usable, then the mirror select
/// sorted by host rank, then direct download links. Streamplay candidates are
/// dropped whenever a non-Streamplay target exists; if Streamplay is literally
/// the only option it is kept so the caller can show the actionable fallback
/// error. All entries share the *page* URL's archive id.
pub fn resolve_candidates(html: &str, page_url: &str) -> Result<Vec<ResolvedMedia>, AppError> {
    let stripped = strip_comments(html);
    let html = stripped.as_str();

    let mut defaults: Vec<(u8, String, String, String)> = Vec::new();
    for url in players(html) {
        let (target, platform) = canonical_target(&url);
        defaults.push((
            rank(&target),
            target,
            platform,
            "default player".to_string(),
        ));
    }

    let mut video_mirrors: Vec<Mirror> = mirrors(html)
        .into_iter()
        .filter(|mirror| mirror.kind == MirrorKind::Video)
        .collect();
    // Stable sort: mirrors with the same rank keep their `data-index` order.
    video_mirrors.sort_by_key(|mirror| rank(&mirror.url));
    let mut ranked: Vec<(u8, String, String, String)> = Vec::new();
    for mirror in video_mirrors {
        let (target, platform) = canonical_target(&mirror.url);
        ranked.push((rank(&target), target, platform, mirror.label));
    }

    let mut download: Vec<(u8, String, String, String)> = Vec::new();
    for link in download_links(html) {
        let (target, platform) = canonical_target(&link.url);
        let platform = if platform.is_empty() {
            "direct".to_string()
        } else {
            platform
        };
        download.push((rank(&target), target, platform, link.label));
    }

    let mut entries = Vec::with_capacity(defaults.len() + ranked.len() + download.len());
    entries.append(&mut defaults);
    entries.append(&mut ranked);
    entries.append(&mut download);

    let has_non_streamplay = entries
        .iter()
        .any(|entry| !super::streamplay::is_streamplay_media(&entry.1));
    if has_non_streamplay {
        entries.retain(|entry| !super::streamplay::is_streamplay_media(&entry.1));
    }
    entries.sort_by_key(|entry| entry.0);

    if entries.is_empty() {
        return Err(no_candidates_error(html, page_url));
    }

    let title = {
        let title = page_title(html);
        if title.is_empty() {
            "DonghuaStream episode".to_string()
        } else {
            title
        }
    };
    let video_id = media_ids::extract_video_id(page_url);
    let mut seen = HashSet::new();
    let candidates: Vec<ResolvedMedia> = entries
        .into_iter()
        .filter_map(|(_, url, platform, _)| {
            // Dedupe on canonical URL: the default iframe and its mirror often
            // point at the very same video.
            if !seen.insert(url.clone()) {
                return None;
            }
            Some(ResolvedMedia {
                is_hls: is_hls_url(&url),
                url,
                title: title.clone(),
                source: SOURCE_KEY.to_string(),
                video_id: video_id.clone(),
                platform,
            })
        })
        .collect();

    if candidates.is_empty() {
        Err(no_candidates_error(html, page_url))
    } else {
        Ok(candidates)
    }
}

/// Page title, trimmed of the site's `Title | Site` suffix.
pub fn page_title(html: &str) -> String {
    if let Some(captures) = h1_re().captures(html) {
        let title = text_of(&captures[1]);
        if !title.is_empty() {
            return title;
        }
    }
    if let Some(captures) = title_re().captures(html) {
        let raw = text_of(&captures[1]);
        return title_separator_re()
            .split(&raw)
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
    }
    String::new()
}

/// Pure parser: episode page HTML → the best resolved media target.
pub fn parse_page(html: &str, page_url: &str) -> Result<ResolvedMedia, AppError> {
    let candidates = resolve_candidates(html, page_url)?;
    // `resolve_candidates` never returns an empty list successfully.
    Ok(candidates
        .into_iter()
        .next()
        .expect("a non-empty candidate list"))
}

/// Fetch and resolve one episode page, returning the best target.
pub async fn resolve(page_url: &str) -> Result<ResolvedMedia, AppError> {
    let mut candidates = resolve_all(page_url).await?;
    Ok(candidates
        .drain(..1)
        .next()
        .expect("resolve_all returned at least one candidate"))
}

/// Fetch one episode page and return *all* targets in ranking order, so a
/// caller can advance to the next candidate if yt-dlp rejects the first one.
/// The page is fetched once; resolved URLs are never written to disk.
pub async fn resolve_all(page_url: &str) -> Result<Vec<ResolvedMedia>, AppError> {
    let url = episode_url(page_url);
    let html = super::fetch_text(&url).await?;
    resolve_candidates(&html, page_url)
}

#[cfg(test)]
mod tests {
    use super::*;

    // From `crates/tsuki-core/src/sources/donghuastream/` up to `src-tauri/`.
    const FIXTURES: &str = "../../../../../tests/fixtures/donghuastream";

    fn fixture(name: &str) -> String {
        include_str_fixture(name).to_string()
    }

    fn include_str_fixture(name: &str) -> &'static str {
        match name {
            "all_mirrors" => {
                include_str!("../../../../../tests/fixtures/donghuastream/episode_all_mirrors.html")
            }
            "streamplay_mirror" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_streamplay_default_dailymotion_mirror.html"
            ),
            "streamplay_only" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_streamplay_only.html"
            ),
            "text_options" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_base64_text_options.html"
            ),
            "download_links" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_download_links.html"
            ),
            "hiatus" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_hiatus_no_player.html"
            ),
            "two_iframes" => {
                include_str!("../../../../../tests/fixtures/donghuastream/episode_two_iframes.html")
            }
            "range_part" => include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_range_part_label.html"
            ),
            _ => panic!("unknown fixture: {name}"),
        }
    }

    const PAGE: &str = r#"
        <html><head><title>Xin Xia Episode 1 | DonghuaStream</title></head>
        <body>
          <h1 class="entry-title">Xin Xia Episode 1</h1>
          <div class="player">
            <iframe data-litespeed-src="about:blank"
                    data-src="https://www.dailymotion.com/embed/video/x8abc12?autoplay=1"></iframe>
          </div>
        </body></html>
    "#;

    #[test]
    fn episode_urls_normalise_onto_the_source_host() {
        assert_eq!(
            episode_url("https://donghuastream.org/xin-xia-episode-1/?x=1"),
            "https://donghuastream.org/xin-xia-episode-1/"
        );
        assert_eq!(
            episode_url("donghuastream.org/xin-xia-episode-1/"),
            "donghuastream.org/xin-xia-episode-1/"
        );
    }

    #[test]
    fn dailymotion_embeds_become_canonical_urls() {
        assert_eq!(
            dailymotion_direct("https://www.dailymotion.com/embed/video/x8abc12?autoplay=1"),
            Some("https://www.dailymotion.com/video/x8abc12".to_string())
        );
        assert_eq!(
            dailymotion_direct("https://www.dailymotion.com/player.html?video=x8abc12"),
            Some("https://www.dailymotion.com/video/x8abc12".to_string())
        );
        assert_eq!(
            dailymotion_direct("https://dai.ly/x8abc12"),
            Some("https://www.dailymotion.com/video/x8abc12".to_string())
        );
        assert_eq!(dailymotion_direct("https://example.com/video.mp4"), None);
    }

    #[test]
    fn players_skip_blank_attributes_and_pick_the_first_real_one() {
        let found = players(PAGE);
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("dailymotion.com/embed/video/x8abc12"));
    }

    #[test]
    fn direct_files_are_preferred_over_unknown_players() {
        let found = vec![
            "https://example.com/embed/1".to_string(),
            "https://cdn.example.com/master.m3u8".to_string(),
        ];
        assert_eq!(
            pick_direct(&found),
            Some("https://cdn.example.com/master.m3u8".to_string())
        );
    }

    #[test]
    fn a_resolved_page_reports_title_platform_and_hls() {
        let media = parse_page(PAGE, "https://donghuastream.org/xin-xia-episode-1/")
            .expect("the page resolves");
        assert_eq!(media.title, "Xin Xia Episode 1");
        assert_eq!(media.source, "donghuastream");
        assert_eq!(media.platform, "dailymotion");
        assert_eq!(media.url, "https://www.dailymotion.com/video/x8abc12");
        assert!(media.video_id.starts_with("dhs-"));
        assert!(!media.is_hls);

        let hls = parse_page(
            r#"<h1>Ep</h1><video src="https://cdn.example/master.m3u8"></video>"#,
            "https://donghuastream.org/ep/",
        )
        .expect("the HLS page resolves");
        assert!(hls.is_hls);
    }

    #[test]
    fn single_quoted_player_attributes_are_recognised() {
        let found = players(
            r#"<iframe src='about:blank' data-litespeed-src='https://geo.dailymotion.com/player/x.html?video=x8abc12'></iframe>"#,
        );
        assert_eq!(
            found,
            vec!["https://geo.dailymotion.com/player/x.html?video=x8abc12"]
        );
    }

    #[test]
    fn streamplay_is_skipped_when_another_player_exists() {
        let found = vec![
            "//play.streamplay.co.in/embed/c095b606-6da2-4772-8fff-83409809148a".to_string(),
            "https://cdn.example/episode.mp4".to_string(),
        ];
        assert_eq!(
            pick_direct(&found),
            Some("https://cdn.example/episode.mp4".to_string())
        );
        // With no alternative, one Streamplay URL is retained so the resolver
        // can look for a replacement using the episode title.
        assert!(
            pick_direct(&found[..1])
                .is_some_and(|url| super::super::streamplay::is_streamplay_media(&url))
        );
    }

    #[test]
    fn pages_without_a_player_are_reported_clearly() {
        let error = parse_page("<h1>Nothing</h1>", "https://donghuastream.org/x/")
            .expect_err("no player means an error");
        assert!(error.message().contains("playable video"));
    }

    #[test]
    fn entities_are_decoded_in_titles() {
        assert_eq!(page_title("<title>A &amp; B &#8211; Site</title>"), "A & B");
        assert_eq!(text_of("<h1>Hello&nbsp;<b>World</b></h1>"), "Hello World");
    }

    /// Fixture trimmed from a live episode page (2026-11-23). The real site
    /// serves the player through `geo.dailymotion.com/player/…?video=…` inside
    /// `data-litespeed-src`, with `src="about:blank"` placeholder first.
    #[test]
    fn a_live_episode_fixture_resolves_to_dailymotion() {
        let html = include_str!("../../../../../tests/fixtures/donghuastream_episode.html");
        let media = parse_page(
            html,
            "https://donghuastream.org/against-the-sky-supreme-episode-539to540-subtitles/",
        )
        .expect("the live page resolves");

        assert_eq!(
            media.url,
            "https://www.dailymotion.com/video/k6aiI8s8MuqFykIKj66"
        );
        assert_eq!(media.platform, "dailymotion");
        assert_eq!(
            media.title,
            "Against the Sky Supreme Episode 539to540 Subtitles"
        );
        assert!(media.video_id.starts_with("dhs-"));
        assert!(!media.is_hls);
    }

    // ---- 1.1.5 mirror-select fixtures ------------------------------------

    #[test]
    fn mirrors_decode_all_four_options() {
        let found = mirrors(&fixture("all_mirrors"));
        assert_eq!(found.len(), 4);
        assert!(found.iter().all(|mirror| mirror.kind == MirrorKind::Video));
        assert_eq!(
            found.iter().map(|mirror| mirror.index).collect::<Vec<_>>(),
            vec![Some(1), Some(2), Some(3), Some(4)]
        );
        assert!(found[0].url.contains("geo.dailymotion.com"));
        assert!(found[1].url.contains("rumble.com"));
        assert!(found[2].url.contains("play.streamplay.co.in"));
        // Protocol-relative option 4 is absolutized but not canonicalized.
        assert_eq!(
            found[3].url,
            "https://ok.ru/videoembed/15224118381235?nochat=1"
        );
    }

    #[test]
    fn mirrors_accept_unpadded_base64() {
        let html = fixture("all_mirrors");
        let select = mirror_select_re().captures(&html).expect("mirror select");
        let raw = mirror_option_re()
            .captures_iter(&select[1])
            .nth(1)
            .and_then(|option| option.get(1))
            .expect("first real option")
            .as_str();
        assert_eq!(raw.len(), 284);
        assert!(!raw.ends_with('='), "the captured option has no padding");
        let decoded = decode_base64(raw).expect("unpadded base64 decodes");
        assert!(decoded.contains("video=k6aiI8s8MuqFykIKj66"));
        // A length that cannot be base64 is rejected rather than guessed at.
        assert!(decode_base64("A").is_none());
    }

    #[test]
    fn plain_text_options_are_classified_as_notices() {
        let html = fixture("text_options");
        let found = mirrors(&html);
        assert_eq!(found.len(), 4);
        assert_eq!(found[0].kind, MirrorKind::Video);
        assert_eq!(found[1].kind, MirrorKind::Video);
        assert_eq!(found[2].kind, MirrorKind::Notice);
        assert_eq!(found[3].kind, MirrorKind::Notice);
        assert!(found[3].url.contains("I uploaded this movie in Parts"));
        // The default player is a protocol-relative OK.RU embed; `players()`
        // absolutizes it so yt-dlp never sees a `//host` URL.
        assert_eq!(
            players(&html)[0],
            "https://ok.ru/videoembed/15164593015475?nochat=1"
        );
        assert!(found[0].url.starts_with("https://ok.ru/"));
        assert_eq!(
            itemprop_label(&html).as_deref(),
            Some("Full✅(Good Sub)(4K)+(Download Link)")
        );
    }

    #[test]
    fn streamplay_default_is_replaced_by_mirror() {
        let html = fixture("streamplay_mirror");
        let defaults = players(&html);
        assert!(defaults[0].contains("play.streamplay.co.in"));
        let candidates = resolve_candidates(&html, "https://donghuastream.org/episode-37-113/")
            .expect("a mirror is available");
        assert_eq!(candidates.len(), 1);
        assert_eq!(
            candidates[0].url,
            "https://www.dailymotion.com/video/x93f9e0"
        );
        assert_eq!(candidates[0].platform, "dailymotion");
        assert!(
            candidates
                .iter()
                .all(|media| !media.url.contains("streamplay"))
        );
    }

    #[test]
    fn only_streamplay_keeps_the_fallback_error() {
        let html = fixture("streamplay_only");
        let candidates = resolve_candidates(&html, "https://donghuastream.org/episode-480/")
            .expect("one Streamplay candidate is kept");
        assert_eq!(candidates.len(), 1);
        assert!(super::super::streamplay::is_streamplay_media(
            &candidates[0].url
        ));
        assert_eq!(candidates[0].platform, "streamplay");
    }

    #[test]
    fn download_links_are_extracted_separately() {
        let html = fixture("download_links");
        let links = download_links(&html);
        assert!(
            links
                .iter()
                .any(|link| link.url.contains("vikingfile.com/f/"))
        );
        assert!(
            links
                .iter()
                .any(|link| link.url.contains("transfernow.net/dl/"))
        );
        assert!(links.iter().all(|link| !link.label.contains("javascript")));
        // Links become candidates only after the ranked video mirrors.
        let candidates = resolve_candidates(&html, "https://donghuastream.org/part-3/")
            .expect("candidates exist");
        assert!(candidates[0].platform == "dailymotion");
        assert!(candidates.iter().any(|media| media.platform == "direct"));
    }

    #[test]
    fn hiatus_page_has_no_player_and_a_specific_error() {
        let html = fixture("hiatus");
        assert!(mirrors(&html).is_empty());
        assert!(players(&html).is_empty());
        assert!(download_links(&html).is_empty());
        assert!(has_episodedl(&html));
        assert_eq!(page_state(&html), PageState::Announcement);
        let error = parse_page(&html, "https://donghuastream.org/episode-53-177/")
            .expect_err("a hiatus page has no video");
        assert!(error.message().contains("announcement or hiatus"));
        assert!(!error.message().contains("Unsupported URL"));
    }

    #[test]
    fn download_only_pages_expose_file_host_links() {
        // A normal page with mirrors and extra file-host links stays playable.
        let with_player = fixture("download_links");
        assert_eq!(page_state(&with_player), PageState::Playable);

        let download_only = r#"
            <div class="bixbox episodedl">
              <div class="soraurlx">
                <a href="https://vikingfile.com/f/abc123">Click here to download</a>
              </div>
            </div>
        "#;
        assert_eq!(page_state(download_only), PageState::DownloadOnly);
        let candidates =
            resolve_candidates(download_only, "https://donghuastream.org/movie-part-1/")
                .expect("file-host links are usable candidates");
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].url, "https://vikingfile.com/f/abc123");
        assert_eq!(candidates[0].platform, "direct");
    }

    #[test]
    fn two_iframes_both_become_candidates_without_duplicates() {
        let html = fixture("two_iframes");
        let found = players(&html);
        assert_eq!(found.len(), 2);
        assert!(found[0].contains("dailymotion.com"));
        assert!(found[1].contains("rumble.com"));
        let candidates = resolve_candidates(&html, "https://donghuastream.org/episode-169/")
            .expect("candidates exist");
        // The Dailymotion default and its mirror are the same video: one entry.
        assert_eq!(
            candidates
                .iter()
                .filter(|media| media.platform == "dailymotion")
                .count(),
            1
        );
        assert!(candidates.iter().any(|media| media.platform == "rumble"));
        assert!(
            candidates
                .iter()
                .all(|media| !media.url.contains("streamplay"))
        );
    }

    #[test]
    fn okru_mirrors_become_canonical_video_urls() {
        let html = fixture("all_mirrors");
        let candidates = resolve_candidates(&html, "https://donghuastream.org/episode-539to540/")
            .expect("candidates exist");
        assert!(
            candidates
                .iter()
                .any(|media| media.url == "https://ok.ru/video/15224118381235")
        );
    }

    #[test]
    fn fixtures_directory_is_reachable() {
        // Guards the include_str! paths above against future crate moves.
        assert!(!FIXTURES.is_empty());
        assert!(
            include_str!(
                "../../../../../tests/fixtures/donghuastream/episode_range_part_label.html"
            )
            .contains("class=\"mirror\"")
        );
        assert_eq!(
            itemprop_label(&fixture("range_part")).as_deref(),
            Some("486~490-Part2 (Good Sub)(4K)+(Download Link)")
        );
    }
}
