//! Streamplay alternative-link resolver.
//!
//! Streamplay embeds are no longer playable by yt-dlp and the site gives us no
//! supported extraction path. This module implements the *alternative link*
//! strategy recorded in `reports/source-fallback.md`: when an episode page
//! resolves to a dead Streamplay embed, look for the same episode on a source
//! yt-dlp can actually play (YouTube search), sanity-check the candidate so a
//! compilation is not mistaken for a single episode, and hand the replacement
//! page to the downloader. Nothing here attempts to decrypt or bypass
//! Streamplay's own player.
//!
//! The stable archive id always comes from the original episode page, so a
//! replacement link does not create a duplicate library entry.

use std::process::Stdio;
use std::sync::OnceLock;
use std::time::Duration;

use regex::Regex;
use tokio::process::Command;
use url::Url;

use crate::downloader::ytdlp::YtDlp;
use crate::error::AppError;

use super::app_data_dir;

const MAX_SEARCH_SECONDS: u64 = 25;
/// Longer than a usual episode; anything above this is a compilation.
const MAX_EPISODE_SECONDS: i64 = 3600;
const MIN_EPISODE_SECONDS: i64 = 60;

/// Hosts that resolve into an embed yt-dlp cannot handle.
pub fn is_streamplay_media(raw: &str) -> bool {
    let raw = raw.trim();
    let raw = if let Some(rest) = raw.strip_prefix("//") {
        format!("https:{rest}")
    } else {
        raw.to_string()
    };
    Url::parse(&raw)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
        .is_some_and(|host| {
            host == "play.streamplay.co.in" || host.ends_with(".play.streamplay.co.in")
        })
}

fn episode_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:EP(?:ISODE)?\s*|\[)(\d{1,4})\]?").expect("episode regex is valid")
    })
}

fn compilation_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\b(full|compilation|collection|all episodes|ep\s*\d+\s*-\s*\d+)\b")
            .expect("compilation regex is valid")
    })
}

#[allow(dead_code)]
fn meta_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?is)<meta[^>]+(?:name|property)=["'](?:og:)?title["'][^>]+content=["']([^"']+)["']"#)
            .expect("meta regex is valid")
    })
}

#[allow(dead_code)]
fn html_title_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?is)<title[^>]*>(.*?)</title>").expect("title regex is valid"))
}

#[allow(dead_code)]
fn clean_title(raw: &str) -> String {
    let without_tags = Regex::new(r"<[^>]+>")
        .map(|re| re.replace_all(raw, " ").into_owned())
        .unwrap_or_else(|_| raw.to_string());
    without_tags
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&quot;", "\"")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// Title shown on a Streamplay embed page, used to build the search query.
#[allow(dead_code)]
pub fn parse_embed_title(html: &str) -> String {
    if let Some(captures) = meta_re().captures(html) {
        let title = clean_title(&captures[1]);
        if !title.is_empty() {
            return title;
        }
    }
    if let Some(captures) = html_title_re().captures(html) {
        let title = clean_title(&captures[1]);
        let title = title
            .split(" - ")
            .next()
            .unwrap_or("")
            .trim_start_matches("Watch ")
            .trim();
        if !title.is_empty() {
            return title.to_string();
        }
    }
    String::new()
}

/// Fetch the embed page title. Failure is non-fatal: the caller still gets a
/// friendly "no replacement" error rather than a network stack trace.
#[allow(dead_code)]
pub async fn embed_title(page_url: &str) -> String {
    match super::fetch_text(page_url).await {
        Ok(html) => parse_embed_title(&html),
        Err(error) => {
            log::warn!("could not read Streamplay title: {}", error.message());
            String::new()
        }
    }
}

/// One ytsearch result: id, title and duration in seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub id: String,
    pub title: String,
    pub duration: i64,
}

/// Parse the TSV emitted by `yt-dlp --print`. Malformed lines are ignored;
/// every field is validated before it can reach a URL or the UI.
pub fn parse_candidates(output: &str) -> Vec<Candidate> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let id = fields.next()?.trim();
            let title = fields.next()?.trim();
            let duration = fields.next()?.trim().parse::<i64>().unwrap_or(0);
            if id.is_empty()
                || title.is_empty()
                || !id
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
            {
                return None;
            }
            Some(Candidate {
                id: id.to_string(),
                title: title.to_string(),
                duration,
            })
        })
        .collect()
}

/// Reject compilations and clips that cannot be the episode we are replacing.
pub fn is_single_episode(candidate: &Candidate) -> bool {
    !compilation_re().is_match(&candidate.title)
        && candidate.duration >= MIN_EPISODE_SECONDS
        && candidate.duration <= MAX_EPISODE_SECONDS
}

/// Score a candidate: exact numbered match first, then a sane duration.
fn score(candidate: &Candidate, number: Option<u32>) -> i64 {
    let mut points = 1000;
    if let Some(number) = number {
        let expected = format!("ep{number}");
        let normalized = candidate.title.to_ascii_lowercase().replace(' ', "");
        if normalized.contains(&expected) {
            points += 500;
        }
        if compilation_re().is_match(&candidate.title) {
            points -= 800;
        }
    }
    // A typical single episode is 18-25 minutes. Penalise outliers.
    let delta = (candidate.duration - 1200).abs();
    points - (delta / 60).min(400)
}

/// Best single-episode candidate for a query, or `None` when nothing looks
/// like a safe replacement. Search failures are logged, never surfaced as the
/// user-facing error (the friendly Streamplay message is more useful).
pub async fn search_alternatives(query: &str, number: Option<u32>) -> Vec<Candidate> {
    let Ok(data_dir) = app_data_dir() else {
        return Vec::new();
    };
    let binary = match YtDlp::locate(data_dir) {
        Ok(binary) => binary,
        Err(error) => {
            log::warn!(
                "yt-dlp unavailable for Streamplay fallback: {}",
                error.message()
            );
            return Vec::new();
        }
    };
    let query = format!("ytsearch8:{query}");
    let output = tokio::time::timeout(
        Duration::from_secs(MAX_SEARCH_SECONDS),
        Command::new(binary.program())
            .args([
                "--flat-playlist",
                "--no-warnings",
                "--no-playlist",
                "--playlist-end",
                "8",
                "--print",
                "%(id)s\t%(title)s\t%(duration)s",
                &query,
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output(),
    )
    .await;

    let output = match output {
        Ok(Ok(output)) if output.status.success() => output,
        Ok(Ok(output)) => {
            log::warn!(
                "ytsearch exited {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
                    .lines()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" | ")
            );
            return Vec::new();
        }
        Ok(Err(error)) => {
            log::warn!("ytsearch could not start: {error}");
            return Vec::new();
        }
        Err(_) => {
            log::warn!("ytsearch timed out after {MAX_SEARCH_SECONDS}s");
            return Vec::new();
        }
    };

    // `--print` always writes UTF-8; lossy conversion cannot inject a URL
    // because every id is validated in `parse_candidates`.
    let text = String::from_utf8_lossy(&output.stdout);
    let mut found: Vec<Candidate> = parse_candidates(&text)
        .into_iter()
        .filter(is_single_episode)
        .collect();
    found.sort_by_key(|candidate| std::cmp::Reverse(score(candidate, number)));
    found.truncate(8);
    found
}

fn episode_number(title: &str) -> Option<u32> {
    episode_re()
        .captures(title)
        .and_then(|captures| captures.get(1))
        .and_then(|match_| match_.as_str().parse::<u32>().ok())
}

/// Build a replacement for an episode whose only player was Streamplay.
///
/// Returns `None` when no trustworthy replacement exists, so the caller can
/// show the existing actionable error instead of guessing.
pub async fn find_alternatives(page_url: &str, title: &str) -> Vec<Candidate> {
    let title = title.trim();
    let number = episode_number(title).or_else(|| episode_number(page_url));
    let query = match number {
        Some(number) => format!("{title} EP{number} donghua english subtitles")
            .replace("  ", " ")
            .trim()
            .to_string(),
        None => format!("{title} donghua english subtitles")
            .trim()
            .to_string(),
    };
    if query.is_empty() {
        return Vec::new();
    }
    let candidates = search_alternatives(&query, number).await;
    log::info!(
        "Streamplay fallback found {} candidate(s) for {title}",
        candidates.len()
    );
    candidates
}

/// Friendly, copyable error shown when no alternative could be found.
pub fn no_alternative_error(raw: &str) -> AppError {
    AppError::source_with(
        "Streamplay.co.in is no longer playable and no working alternative was found for this episode. Try another source or a different episode.",
        format!("unresolved Streamplay media: {raw}"),
    )
}

/// Used only by tests to exercise URL detection without a running server.
pub(crate) fn _assert_streamplay_hosts() {
    debug_assert!(is_streamplay_media(
        "https://play.streamplay.co.in/embed/abc"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_streamplay_media_and_ignores_other_hosts() {
        assert!(is_streamplay_media(
            "https://play.streamplay.co.in/embed/c095b606-6da2-4772-8fff-83409809148a"
        ));
        assert!(is_streamplay_media("//play.streamplay.co.in/embed/abc"));
        assert!(!is_streamplay_media(
            "https://www.dailymotion.com/video/k4Sbv6kxJJvQ1vE75Ug"
        ));
        assert!(!is_streamplay_media("not a url"));
    }

    #[test]
    fn parses_tsv_candidates_and_drops_garbage() {
        let output = "ZqO6DJl53Sg\t【Big Brother S2】EP14 | Chinese Anime\t1288\n\
                      ghURLLelHrM\t【Big Brother S2】EP14-39 FULL\t24544\n\
                      bad id\tsomething\t120\n\
                      brokenline\n";
        let candidates = parse_candidates(output);
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].id, "ZqO6DJl53Sg");
        assert_eq!(candidates[0].duration, 1288);
        assert!(is_single_episode(&candidates[0]));
        assert!(!is_single_episode(&candidates[1]));
    }

    #[test]
    fn reads_embed_title_from_meta_or_title_tag() {
        let html = r#"<html><head><meta name="og:title" content="Big brother 14"></head></html>"#;
        assert_eq!(parse_embed_title(html), "Big brother 14");
        let html = "<html><head><title>Watch Big brother 14 - Donghuaplay</title></head></html>";
        assert_eq!(parse_embed_title(html), "Big brother 14");
    }

    #[test]
    fn episode_number_prefers_explicit_episode_markers() {
        assert_eq!(
            episode_number("My Senior Brother Season 2 Episode 14 [14]"),
            Some(14)
        );
        assert_eq!(episode_number("Big Brother S2 EP14"), Some(14));
        assert_eq!(episode_number("no number here"), None);
    }
}
