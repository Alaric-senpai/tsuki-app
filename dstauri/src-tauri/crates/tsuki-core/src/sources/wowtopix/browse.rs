//! Catalog, filter and series parsing for wowtopix.com.
//!
//! The live site is an episode-post WordPress blog, not the `/anime/<slug>/`
//! archive theme the original fixture assumed. Series are category archives
//! (`/category/<slug>/`) whose articles are individual episode posts. Every
//! parser is a pure function over a fetched HTML string.

use std::collections::HashSet;

use regex::Regex;
use url::Url;

use super::{BASE, SOURCE_KEY, is_wowtopix_host};
use crate::config::now_iso8601;
use crate::error::AppError;
use crate::sources::browse::{
    CatalogFilters, CatalogPage, Genre, SourceCard, SourceEpisode, SourceSeries,
};
use crate::sources::donghuastream::browse::{CatalogQuery, has_next_page};
use crate::sources::{cache, fetch_text};

const NAMESPACE: &str = "wowtopix";

fn rx(pattern: &str) -> Option<Regex> {
    Regex::new(pattern).ok()
}

fn decode_entities(input: &str) -> String {
    input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#8211;", "–")
        .replace("&#8216;", "‘")
        .replace("&#8217;", "’")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("\\/", "/")
}

fn text_of(input: &str) -> String {
    let without_tags = rx(r"(?is)<[^>]+>")
        .map(|re| re.replace_all(input, " ").to_string())
        .unwrap_or_else(|| input.to_string());
    let decoded = decode_entities(&without_tags);
    rx(r"\s+")
        .map(|re| re.replace_all(decoded.trim(), " ").to_string())
        .unwrap_or_else(|| decoded.trim().to_string())
}

/// Read an attribute from one tag, accepting both quote styles and the
/// backslash escaping WordPress uses inside inline scripts.
fn attr_of(tag: &str, name: &str) -> String {
    let pattern = format!(
        r#"(?is)\b{}\s*=\s*(?:"([^"]*)"|'([^']*)')"#,
        regex::escape(name)
    );
    rx(&pattern)
        .and_then(|re| {
            re.captures(tag).map(|caps| {
                let value = caps
                    .get(1)
                    .or_else(|| caps.get(2))
                    .map(|m| m.as_str())
                    .unwrap_or("");
                decode_entities(value).trim().to_string()
            })
        })
        .unwrap_or_default()
}

fn first_group(pattern: &str, html: &str) -> String {
    rx(pattern)
        .and_then(|re| re.captures(html).map(|caps| caps[1].to_string()))
        .unwrap_or_default()
}

fn first_text(pattern: &str, html: &str) -> String {
    text_of(&first_group(pattern, html))
}

fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.trim().as_bytes()).collect()
}

fn article_blocks(html: &str) -> Vec<&str> {
    rx(r"(?is)<article\b[^>]*>.*?</article>")
        .map(|re| re.find_iter(html).map(|found| found.as_str()).collect())
        .unwrap_or_default()
}

/// All category links in a fragment, as `(url, label)`.
fn category_links(html: &str) -> Vec<(String, String)> {
    let Some(link) = rx(r#"(?is)<a\b[^>]*>.*?</a>"#) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for found in link.find_iter(html) {
        let tag = found.as_str();
        let href = attr_of(tag, "href");
        if !href.contains("/category/") {
            continue;
        }
        let label = text_of(tag);
        if label.is_empty() {
            continue;
        }
        out.push((crate::sources::absolute_media_url(&href), label));
    }
    out
}

fn slug_from_url(raw: &str) -> String {
    let path = Url::parse(raw)
        .map(|parsed| parsed.path().to_string())
        .unwrap_or_else(|_| raw.split('?').next().unwrap_or_default().to_string());
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    for marker in ["category", "anime"] {
        if let Some(position) = segments.iter().position(|part| *part == marker)
            && let Some(slug) = segments.get(position + 1)
        {
            return (*slug).to_string();
        }
    }
    segments
        .last()
        .map(|slug| (*slug).to_string())
        .unwrap_or_default()
}

/// Canonical series URL for a category slug or a full page URL.
pub fn series_url(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let (host, slug) =
        if raw.starts_with("//") || raw.starts_with("http://") || raw.starts_with("https://") {
            let absolute = crate::sources::absolute_media_url(raw);
            let parsed = Url::parse(&absolute).ok()?;
            let host = parsed.host_str()?.to_ascii_lowercase();
            if !is_wowtopix_host(&host) {
                return None;
            }
            (host, slug_from_url(&absolute))
        } else {
            let host = Url::parse(BASE).ok()?.host_str()?.to_ascii_lowercase();
            (host, raw.trim_matches('/').to_string())
        };
    if slug.is_empty()
        || !slug
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return None;
    }
    Some(format!("https://{host}/category/{slug}/"))
}

fn poster_of(article: &str) -> String {
    let Some(image) = rx(r"(?is)<img\b[^>]*>") else {
        return String::new();
    };
    image
        .find(article)
        .map(|tag| {
            let lazy = attr_of(tag.as_str(), "data-src");
            let src = if lazy.is_empty() {
                attr_of(tag.as_str(), "src")
            } else {
                lazy
            };
            if src.starts_with("data:") {
                String::new()
            } else {
                crate::sources::absolute_media_url(&src)
            }
        })
        .unwrap_or_default()
}

/// Series cards derived from the category of each episode post.
pub fn parse_cards(html: &str) -> Vec<SourceCard> {
    let mut cards = Vec::new();
    let mut seen = HashSet::new();
    for article in article_blocks(html) {
        let (url, title) = match category_links(article).into_iter().next() {
            Some((url, title)) => (url, title),
            None => {
                // A category archive has no category link on its own articles;
                // fall back to the page's own heading when available.
                let title = first_text(
                    r#"(?is)<h1[^>]*class="page-header-title"[^>]*>(.*?)</h1>"#,
                    html,
                );
                let slug = slug_from_url(&title);
                if title.is_empty() || slug.is_empty() {
                    continue;
                }
                let Some(url) = series_url(&slug) else {
                    continue;
                };
                (url, title)
            }
        };
        let Some(slug) = Url::parse(&url)
            .ok()
            .map(|parsed| slug_from_url(parsed.path()))
            .filter(|slug| !slug.is_empty())
        else {
            continue;
        };
        if !seen.insert(url.clone()) {
            continue;
        }
        cards.push(SourceCard {
            id: slug,
            title: title
                .trim_start_matches("Showing posts from")
                .trim()
                .trim_start_matches("Category:")
                .trim()
                .to_string(),
            url,
            thumbnail: poster_of(article),
            status: String::new(),
            kind: String::new(),
            episode_text: first_text(
                r#"(?is)<span\s+class="meta-episode"[^>]*>(.*?)</span>"#,
                article,
            ),
            source: SOURCE_KEY.to_string(),
        });
    }
    cards
}

fn episode_number_from(label: &str, title: &str) -> Option<i64> {
    for text in [label, title] {
        let pattern = r"(?i)\b(?:ep|episode)\s*#?\s*(\d+)";
        if let Some(value) = rx(pattern).and_then(|re| re.captures(text))
            && let Ok(number) = value[1].parse::<i64>()
        {
            return Some(number);
        }
    }
    None
}

/// Episode rows from the category archive's article links.
pub fn parse_episodes(html: &str) -> Vec<SourceEpisode> {
    let mut episodes = Vec::new();
    for article in article_blocks(html) {
        let Some(link) = rx(r#"(?is)<h2[^>]*class="entry-header-title"[^>]*>\s*<a\b[^>]*>.*?</a>"#)
            .and_then(|re| re.find(article).map(|found| found.as_str().to_string()))
        else {
            continue;
        };
        let url = crate::sources::absolute_media_url(&attr_of(&link, "href"));
        if url.is_empty() {
            continue;
        }
        let title = text_of(&link);
        let number_text = first_text(
            r#"(?is)<span\s+class="meta-episode"[^>]*>(.*?)</span>"#,
            article,
        );
        let date = first_text(
            r#"(?is)<time[^>]*class="entry-date"[^>]*>(.*?)</time>"#,
            article,
        );
        episodes.push(SourceEpisode {
            url,
            title: title.clone(),
            episode_number: episode_number_from(&number_text, &title),
            number_text,
            date,
        });
    }
    episodes
}

/// Whole category page → shared Explore payload.
pub fn parse_series(html: &str, page_url: &str) -> Option<SourceSeries> {
    let heading = first_text(
        r#"(?is)<h1[^>]*class="page-header-title"[^>]*>(.*?)</h1>"#,
        html,
    );
    let title = heading
        .trim_start_matches("Showing posts from")
        .trim()
        .trim_start_matches("Category:")
        .trim()
        .to_string();
    let title = if title.is_empty() {
        article_blocks(html)
            .first()
            .and_then(|article| {
                category_links(article)
                    .first()
                    .map(|(_, label)| label.clone())
            })
            .unwrap_or_default()
    } else {
        title
    };
    if title.is_empty() {
        return None;
    }
    let episodes = parse_episodes(html);
    let thumbnail = article_blocks(html)
        .first()
        .map(|article| poster_of(article))
        .unwrap_or_default();
    let description = first_text(
        r#"(?is)<meta\s+name="description"\s+content="([^"]+)""#,
        html,
    );
    let mut genres = Vec::new();
    for article in article_blocks(html) {
        for (_, label) in category_links(article) {
            if !genres.iter().any(|genre| genre == &label) {
                genres.push(label);
            }
        }
    }
    Some(SourceSeries {
        source: SOURCE_KEY.to_string(),
        id: Url::parse(page_url)
            .map(|parsed| slug_from_url(parsed.path()))
            .unwrap_or_else(|_| slug_from_url(page_url)),
        title: title.clone(),
        url: page_url.to_string(),
        thumbnail,
        description,
        status: String::new(),
        kind: String::new(),
        studio: String::new(),
        network: String::new(),
        released: String::new(),
        duration: String::new(),
        season: String::new(),
        genres,
        episode_count: episodes.len(),
        episodes,
        recommendations: Vec::new(),
    })
}

fn clean_genre(raw: &str) -> String {
    let slug = raw.trim().trim_matches('/').to_ascii_lowercase();
    if slug.is_empty()
        || !slug
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        String::new()
    } else {
        slug
    }
}

fn clean_option(raw: &str) -> String {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty()
        || value.len() > 40
        || !value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == ' ')
    {
        String::new()
    } else {
        value
    }
}

/// Home/category/search URLs including WordPress `/page/N/` pagination.
pub fn catalog_url(query: &CatalogQuery) -> String {
    let page = query.page.max(1);
    let search = query.search.trim();
    let suffix = |page: usize| {
        if page > 1 {
            format!("/page/{page}/")
        } else {
            "/".to_string()
        }
    };
    if !search.is_empty() {
        return format!("{BASE}{}?s={}", suffix(page), enc(search));
    }
    let genre = clean_genre(&query.genre);
    if !genre.is_empty() {
        return format!("{BASE}/category/{genre}{}", suffix(page));
    }
    let mut params = Vec::new();
    for (key, value) in [
        ("status", clean_option(&query.status)),
        ("type", clean_option(&query.kind)),
        ("order", clean_option(&query.order)),
    ] {
        if !value.is_empty() {
            params.push(format!("{key}={}", enc(&value)));
        }
    }
    if params.is_empty() {
        format!("{BASE}{}", suffix(page))
    } else {
        format!("{BASE}{}?{}", suffix(page), params.join("&"))
    }
}

/// Categories found on the home grid become the Explore genre chips.
pub fn parse_filters(html: &str) -> CatalogFilters {
    let mut genres = Vec::new();
    for (slug, label) in category_links(html) {
        let slug = slug_from_url(&slug);
        if slug.is_empty() || genres.iter().any(|genre: &Genre| genre.slug == slug) {
            continue;
        }
        genres.push(Genre { slug, label });
    }
    CatalogFilters {
        genres,
        orders: Vec::new(),
        statuses: Vec::new(),
        kinds: Vec::new(),
        ..CatalogFilters::default()
    }
}

pub async fn filters(cache_minutes: u32, refresh: bool) -> Result<CatalogFilters, AppError> {
    if !refresh
        && let Some(hit) = cache::read::<CatalogFilters>(NAMESPACE, "filters", cache_minutes)
    {
        return Ok(hit.value);
    }
    let url = format!("{BASE}/");
    let html = fetch_text(&url).await?;
    let parsed = parse_filters(&html);
    if parsed.genres.is_empty() {
        return Err(AppError::source_with(
            "wowtopix.com did not list any series categories. The site layout may have changed.",
            url,
        ));
    }
    cache::write(NAMESPACE, "filters", &parsed, cache_minutes);
    Ok(parsed)
}

pub async fn catalog(
    query: &CatalogQuery,
    cache_minutes: u32,
    refresh: bool,
) -> Result<CatalogPage, AppError> {
    let url = catalog_url(query);
    let search = query.search.trim().to_string();
    let mode = if search.is_empty() {
        "catalog"
    } else {
        "search"
    };
    let page = query.page.max(1);
    let key = format!("{mode}:{page}:{url}");
    if !refresh && let Some(hit) = cache::read::<CatalogPage>(NAMESPACE, &key, cache_minutes) {
        let mut cached = hit.value;
        cached.cached = true;
        cached.age_seconds = hit.age_seconds;
        return Ok(cached);
    }
    let html = fetch_text(&url).await?;
    let mut cards = parse_cards(&html);
    if cards.is_empty() && mode == "catalog" && page == 1 {
        return Err(AppError::source_with(
            "wowtopix.com's series categories did not contain any posts. The site layout may have changed.",
            url,
        ));
    }
    let has_more = !cards.is_empty() && has_next_page(&html);
    if query.limit > 0 {
        cards.truncate(query.limit);
    }
    let result = CatalogPage {
        source: SOURCE_KEY.to_string(),
        mode: mode.to_string(),
        query: search,
        page,
        has_more,
        total: cards.len(),
        cards,
        cached: false,
        age_seconds: 0,
        fetched_at: now_iso8601(),
    };
    cache::write(NAMESPACE, &key, &result, cache_minutes);
    Ok(result)
}

pub async fn series(id: &str, cache_minutes: u32, refresh: bool) -> Result<SourceSeries, AppError> {
    let url = series_url(id).ok_or_else(|| {
        AppError::source_with("That is not a wowtopix.com series id.", id.to_string())
    })?;
    let key = format!("series:{url}");
    if !refresh && let Some(hit) = cache::read::<SourceSeries>(NAMESPACE, &key, cache_minutes) {
        return Ok(hit.value);
    }
    let html = fetch_text(&url).await?;
    let parsed = parse_series(&html, &url).ok_or_else(|| {
        AppError::source_with(
            "wowtopix.com did not return series details. The site layout may have changed.",
            url.clone(),
        )
    })?;
    cache::write(NAMESPACE, &key, &parsed, cache_minutes);
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = include_str!("../../../../../tests/fixtures/wowtopix_catalog.html");
    const DETAIL: &str = include_str!("../../../../../tests/fixtures/wowtopix_series.html");

    #[test]
    fn cards_and_filters_parse_from_live_episode_markup() {
        let cards = parse_cards(CATALOG);
        assert!(!cards.is_empty());
        let card = cards
            .iter()
            .find(|card| card.id == "martial-universe-season-7")
            .expect("live catalog contains the Martial Universe category");
        assert_eq!(
            card.url,
            "https://wowtopix.com/category/martial-universe-season-7/"
        );
        assert_eq!(card.title, "Martial Universe Season 7");
        assert!(card.thumbnail.contains("martial-universe-season-7"));
        let filters = parse_filters(CATALOG);
        assert!(
            filters
                .genres
                .iter()
                .any(|genre| genre.slug == "martial-universe-season-7")
        );
    }

    #[test]
    fn catalog_urls_follow_wordpress_pagination() {
        assert_eq!(
            catalog_url(&CatalogQuery::default()),
            "https://wowtopix.com/"
        );
        let paged = CatalogQuery {
            page: 2,
            ..CatalogQuery::default()
        };
        assert_eq!(catalog_url(&paged), "https://wowtopix.com/page/2/");
        let genre = CatalogQuery {
            genre: "martial-universe-season-7".into(),
            ..CatalogQuery::default()
        };
        assert_eq!(
            catalog_url(&genre),
            "https://wowtopix.com/category/martial-universe-season-7/"
        );
        let search = CatalogQuery {
            search: "martial universe".into(),
            page: 2,
            ..CatalogQuery::default()
        };
        assert_eq!(
            catalog_url(&search),
            "https://wowtopix.com/page/2/?s=martial+universe"
        );
        let injected = CatalogQuery {
            genre: "../etc".into(),
            ..CatalogQuery::default()
        };
        assert_eq!(catalog_url(&injected), "https://wowtopix.com/");
    }

    #[test]
    fn series_and_episodes_parse_from_live_category_markup() {
        let series = parse_series(
            DETAIL,
            "https://wowtopix.com/category/martial-universe-season-7/",
        )
        .expect("live-shaped category fixture");
        assert_eq!(series.source, SOURCE_KEY);
        assert_eq!(series.id, "martial-universe-season-7");
        assert_eq!(series.title, "Martial Universe Season 7");
        assert!(series.episode_count >= 1);
        assert!(
            series
                .episodes
                .iter()
                .any(|episode| episode.episode_number == Some(1))
        );
        assert!(
            series
                .genres
                .iter()
                .any(|genre| genre == "Martial Universe Season 7")
        );
    }

    #[test]
    fn series_ids_accept_slugs_and_www_urls_only() {
        assert_eq!(
            series_url("martial-universe-season-7"),
            Some("https://wowtopix.com/category/martial-universe-season-7/".to_string())
        );
        assert_eq!(
            series_url("https://www.wowtopix.com/category/martial-universe-season-7/"),
            Some("https://www.wowtopix.com/category/martial-universe-season-7/".to_string())
        );
        assert_eq!(series_url("../etc"), None);
        assert_eq!(series_url("https://example.org/anime/x/"), None);
    }
}
