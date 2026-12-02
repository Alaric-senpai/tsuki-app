//! Remote catalogs, shared by the desktop app and the TUI.
//!
//! Explore never reads the local library. Everything here talks to a remote
//! source through [`crate::sources`], and the only writes are the explicit
//! "add to library" / "add and download" actions.
//!
//! The Tauri commands in `src/commands/explore.rs` are thin wrappers around
//! these functions so `tsuki-cli` behaves identically.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;

use crate::actions::enqueue_episode;
use crate::banners::fetch_remote_banner;
use crate::db::models::EpisodeEntry;
use crate::db::queries;
use crate::downloader::DownloadSnapshot;
use crate::error::AppError;
use crate::media_ids::extract_video_id;
use crate::sources::animecube_live;
use crate::sources::animekhor;
use crate::sources::animexin;
use crate::sources::browse::{CatalogFilters, CatalogPage, SourceSeries};
use crate::sources::donghuastream;
use crate::sources::donghuastream::browse::{self, CatalogExtras, CatalogQuery};
use crate::sources::dongsub;
use crate::sources::lmanime;
use crate::sources::luciferdonghua;
use crate::sources::wowtopix;
use crate::state::AppState;

/// Every source key Explore accepts, in the order the dropdown lists them.
pub const SOURCE_KEYS: [&str; 8] = [
    donghuastream::SOURCE_KEY,
    animecube_live::SOURCE_KEY,
    animekhor::SOURCE_KEY,
    dongsub::SOURCE_KEY,
    lmanime::SOURCE_KEY,
    wowtopix::SOURCE_KEY,
    luciferdonghua::SOURCE_KEY,
    animexin::SOURCE_KEY,
];

/// One entry in the source picker.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceInfo {
    pub key: String,
    pub label: String,
    /// Unavailable sources stay visible but disabled, so the picker explains
    /// what is coming instead of silently hiding it.
    pub available: bool,
    pub note: String,
}

/// Result of adding a remote series (and optionally queueing its episodes).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceImportResult {
    pub series_id: i64,
    pub series_name: String,
    pub added: i64,
    pub updated: i64,
    pub total: i64,
    pub queued: Vec<DownloadSnapshot>,
    /// Per-episode enqueue problems; the import itself still succeeded.
    pub warnings: Vec<String>,
}

/// Sources offered by the Explore picker.
pub fn source_infos(youtube_enabled: bool) -> Vec<SourceInfo> {
    vec![
        SourceInfo {
            key: "donghuastream".to_string(),
            label: "DonghuaStream".to_string(),
            available: true,
            note: "Search, genres and trending. No account needed.".to_string(),
        },
        SourceInfo {
            key: animecube_live::SOURCE_KEY.to_string(),
            label: "AnimeCube".to_string(),
            available: true,
            note: "Live catalog and downloads. No account needed.".to_string(),
        },
        SourceInfo {
            key: animekhor::SOURCE_KEY.to_string(),
            label: "AnimeKhor".to_string(),
            available: true,
            note: "No account needed.".to_string(),
        },
        SourceInfo {
            key: dongsub::SOURCE_KEY.to_string(),
            label: "DongSub".to_string(),
            available: true,
            note: "Catalog and downloads. No account needed.".to_string(),
        },
        SourceInfo {
            key: lmanime::SOURCE_KEY.to_string(),
            label: "LMAnime".to_string(),
            available: true,
            note: "Catalog and downloads. No account needed.".to_string(),
        },
        SourceInfo {
            key: wowtopix::SOURCE_KEY.to_string(),
            label: "WowtPix".to_string(),
            available: true,
            note: "Catalog and downloads. No account needed.".to_string(),
        },
        SourceInfo {
            key: luciferdonghua::SOURCE_KEY.to_string(),
            label: "Lucifer Donghua".to_string(),
            available: true,
            note: "Also covers Mister Donghua. No account needed.".to_string(),
        },
        SourceInfo {
            key: animexin::SOURCE_KEY.to_string(),
            label: "AnimeXin".to_string(),
            available: true,
            note: "Catalog and downloads. No account needed.".to_string(),
        },
        SourceInfo {
            key: "youtube".to_string(),
            label: "YouTube".to_string(),
            available: youtube_enabled,
            note: if youtube_enabled {
                "Opted in. Search runs only when you submit a query.".to_string()
            } else {
                "Optional source — enable YouTube and add an API key in Settings.".to_string()
            },
        },
    ]
}

/// Reject a source key that no scraper owns.
pub fn ensure_source(source: &str) -> Result<&str, AppError> {
    let source = source.trim();
    if SOURCE_KEYS
        .iter()
        .any(|key| source.eq_ignore_ascii_case(key))
    {
        Ok(source)
    } else {
        Err(AppError::source_with(
            "That source is not available yet.",
            format!("requested source: {source}"),
        ))
    }
}

/// Full details for one remote series, including its episode list.
pub async fn remote_series(
    source: &str,
    id: &str,
    minutes: u32,
    refresh: bool,
) -> Result<SourceSeries, AppError> {
    let mut series = if source.eq_ignore_ascii_case(animekhor::SOURCE_KEY) {
        animekhor::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(animecube_live::SOURCE_KEY) {
        animecube_live::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(dongsub::SOURCE_KEY) {
        dongsub::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(lmanime::SOURCE_KEY) {
        lmanime::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(wowtopix::SOURCE_KEY) {
        wowtopix::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(luciferdonghua::SOURCE_KEY) {
        luciferdonghua::series(id, minutes, refresh).await?
    } else if source.eq_ignore_ascii_case(animexin::SOURCE_KEY) {
        animexin::series(id, minutes, refresh).await?
    } else {
        browse::series(id, minutes, refresh).await?
    };
    enrich_series(&mut series, source, minutes, refresh).await;
    Ok(series)
}

/// Fill the metadata fields several scrapers leave empty and supply
/// recommendations from the same source's catalog. This is deliberately
/// best-effort: a broken catalog must never fail a series detail request.
async fn enrich_series(series: &mut SourceSeries, source: &str, minutes: u32, refresh: bool) {
    if series.episode_count == 0 {
        series.episode_count = series.episodes.len();
    }
    for (field, pattern) in [
        ("studio", r"(?i)\bstudio\s*[:]\s*([^\n,|]+)"),
        ("network", r"(?i)\bnetwork\s*[:]\s*([^\n,|]+)"),
        ("released", r"(?i)\breleased\s*[:]\s*([^\n,|]+)"),
        ("duration", r"(?i)\bduration\s*[:]\s*([^\n,|]+)"),
        ("season", r"(?i)\bseason\s*[:]\s*([^\n,|]+)"),
    ] {
        let current = match field {
            "studio" => &series.studio,
            "network" => &series.network,
            "released" => &series.released,
            "duration" => &series.duration,
            _ => &series.season,
        };
        if !current.trim().is_empty() || series.description.is_empty() {
            continue;
        }
        if let Ok(re) = regex::Regex::new(pattern)
            && let Some(value) = re
                .captures(&series.description)
                .map(|caps| caps[1].trim().to_string())
                .filter(|value| !value.is_empty())
        {
            match field {
                "studio" => series.studio = value,
                "network" => series.network = value,
                "released" => series.released = value,
                "duration" => series.duration = value,
                _ => series.season = value,
            }
        }
    }

    if (series.thumbnail.trim().is_empty() || series.recommendations.is_empty())
        && let Ok(page) = remote_catalog(
            source,
            &CatalogQuery {
                search: String::new(),
                genre: String::new(),
                order: String::new(),
                status: String::new(),
                kind: String::new(),
                page: 1,
                limit: 24,
            },
            minutes,
            refresh,
        )
        .await
    {
        if series.thumbnail.trim().is_empty()
            && let Some(card) = page.cards.iter().find(|card| {
                card.url == series.url || card.id == series.id || card.title == series.title
            })
        {
            series.thumbnail = card.thumbnail.clone();
        }
        if series.recommendations.is_empty() {
            series.recommendations = page
                .cards
                .into_iter()
                .filter(|card| card.url != series.url && card.id != series.id)
                .take(6)
                .collect();
        }
    }
}

/// Trending / genre / search results for one source.
pub async fn remote_catalog(
    source: &str,
    query: &CatalogQuery,
    minutes: u32,
    refresh: bool,
) -> Result<CatalogPage, AppError> {
    if source.eq_ignore_ascii_case(animekhor::SOURCE_KEY) {
        animekhor::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(animecube_live::SOURCE_KEY) {
        animecube_live::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(dongsub::SOURCE_KEY) {
        dongsub::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(lmanime::SOURCE_KEY) {
        lmanime::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(wowtopix::SOURCE_KEY) {
        wowtopix::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(luciferdonghua::SOURCE_KEY) {
        luciferdonghua::catalog(query, minutes, refresh).await
    } else if source.eq_ignore_ascii_case(animexin::SOURCE_KEY) {
        animexin::catalog(query, minutes, refresh).await
    } else {
        browse::catalog(query, minutes, refresh).await
    }
}

/// Genre chips and sort/status/type options for one source.
pub async fn remote_filters(
    source: &str,
    minutes: u32,
    refresh: bool,
) -> Result<CatalogFilters, AppError> {
    if source.eq_ignore_ascii_case(animekhor::SOURCE_KEY) {
        Err(AppError::source_with(
            "AnimeKhor filters are read from its catalog page.",
            source.to_string(),
        ))
    } else if source.eq_ignore_ascii_case(animecube_live::SOURCE_KEY) {
        animecube_live::filters(minutes, refresh).await
    } else if source.eq_ignore_ascii_case(dongsub::SOURCE_KEY) {
        dongsub::filters(minutes, refresh).await
    } else if source.eq_ignore_ascii_case(lmanime::SOURCE_KEY) {
        lmanime::filters(minutes, refresh).await
    } else if source.eq_ignore_ascii_case(wowtopix::SOURCE_KEY) {
        wowtopix::filters(minutes, refresh).await
    } else if source.eq_ignore_ascii_case(luciferdonghua::SOURCE_KEY) {
        luciferdonghua::filters(minutes, refresh).await
    } else if source.eq_ignore_ascii_case(animexin::SOURCE_KEY) {
        animexin::filters(minutes, refresh).await
    } else {
        browse::filters(minutes, refresh).await
    }
}

/// Catalog query that respects the configured result limit and cache age.
pub async fn catalog(
    state: &AppState,
    source: &str,
    query: CatalogQuery,
    refresh: bool,
) -> Result<CatalogPage, AppError> {
    let source = ensure_source(source)?;
    let explore = state.config()?.explore.clone();
    let mut query = query;
    if query.limit == 0 {
        query.limit = explore.result_limit as usize;
    }
    remote_catalog(source, &query, explore.cache_minutes, refresh).await
}

/// Catalog query with DonghuaStream's source-specific season, studio and
/// subtitle filters. Other sources reject non-empty extras rather than silently
/// dropping them.
pub async fn catalog_with(
    state: &AppState,
    source: &str,
    query: CatalogQuery,
    extras: CatalogExtras,
    refresh: bool,
) -> Result<CatalogPage, AppError> {
    let source = ensure_source(source)?;
    let explore = state.config()?.explore.clone();
    let mut query = query;
    if query.limit == 0 {
        query.limit = explore.result_limit as usize;
    }
    let minutes = explore.cache_minutes;
    if source.eq_ignore_ascii_case(donghuastream::SOURCE_KEY) {
        browse::catalog_with(&query, &extras, minutes, refresh).await
    } else if extras.season.trim().is_empty()
        && extras.studio.trim().is_empty()
        && extras.sub.trim().is_empty()
    {
        remote_catalog(source, &query, minutes, refresh).await
    } else {
        Err(AppError::source_with(
            "Those filters are only available for DonghuaStream.",
            source.to_string(),
        ))
    }
}

/// Filters for the Explore screen.
pub async fn filters(
    state: &AppState,
    source: &str,
    refresh: bool,
) -> Result<CatalogFilters, AppError> {
    let source = ensure_source(source)?;
    let minutes = state.config()?.explore.cache_minutes;
    remote_filters(source, minutes, refresh).await
}

/// Full details for one remote series using the configured cache age.
pub async fn series(
    state: &AppState,
    source: &str,
    id: &str,
    refresh: bool,
) -> Result<SourceSeries, AppError> {
    let source = ensure_source(source)?;
    let minutes = state.config()?.explore.cache_minutes;
    remote_series(source, id, minutes, refresh).await
}

/// One "add to library" request.
#[derive(Debug, Clone, Default)]
pub struct ImportRequest {
    pub source: String,
    pub id: String,
    /// Empty means "every episode".
    pub episode_urls: Vec<String>,
    /// Queue the imported episodes for download immediately.
    pub download: bool,
    /// Append to an existing library entry instead of creating one.
    pub target_series_id: Option<i64>,
    /// Name for a new entry; empty falls back to the remote title.
    pub series_name: Option<String>,
}

/// Add a remote series to the library, optionally queueing its episodes.
///
/// `on_new_root` is called with the folder of a newly created entry so the
/// desktop app can extend its media scope. The TUI passes `None`.
pub async fn import_series(
    state: &AppState,
    request: ImportRequest,
    on_new_root: Option<&(dyn Fn(&Path) + Send + Sync)>,
) -> Result<SourceImportResult, AppError> {
    let source = ensure_source(&request.source)?;
    let minutes = state.config()?.explore.cache_minutes;
    let remote = remote_series(source, &request.id, minutes, false).await?;

    let selected: Vec<&crate::sources::browse::SourceEpisode> = if request.episode_urls.is_empty() {
        remote.episodes.iter().collect()
    } else {
        let wanted: HashSet<&str> = request.episode_urls.iter().map(String::as_str).collect();
        remote
            .episodes
            .iter()
            .filter(|episode| wanted.contains(episode.url.as_str()))
            .collect()
    };

    if selected.is_empty() {
        return Err(AppError::source_with(
            "No episodes were selected.",
            format!("{} offers {} episodes", remote.title, remote.episode_count),
        ));
    }

    let pool = state.db().pool();
    let mut banner_warning: Option<String> = None;
    let (series_id, series_name) = match request.target_series_id {
        Some(target) => {
            let existing = queries::get_series_summary_by_id(pool, target)
                .await?
                .ok_or_else(|| {
                    AppError::db_with(
                        "That library entry no longer exists.",
                        format!("series id {target}"),
                    )
                })?;
            (existing.id, existing.name)
        }
        None => {
            let requested = request.series_name.unwrap_or_default();
            let name = if requested.trim().is_empty() {
                remote.title.as_str()
            } else {
                requested.trim()
            };
            // `create_series` also creates (or reuses) the per-series folder.
            let created = queries::create_series(pool, name, None, &remote.description).await?;
            let folder = std::path::PathBuf::from(&created.save_dir);
            if let Some(register) = on_new_root {
                register(&folder);
            }
            state.add_download_root(folder);
            // Cache the source poster so a new entry has artwork offline.
            // Artwork is best-effort: a broken image must not fail the import.
            if let Err(error) = fetch_remote_banner(
                pool,
                state.data_dir(),
                created.id,
                &remote.thumbnail,
                source,
            )
            .await
            {
                log::warn!(
                    "could not cache banner for series {}: {}",
                    created.id,
                    error.message()
                );
                banner_warning = Some(
                    "The poster could not be cached; the library will use a placeholder."
                        .to_string(),
                );
            }
            (created.id, created.name)
        }
    };
    // Remember where this entry came from so the Home "Updates" section can
    // re-check the page later.
    queries::set_series_source(pool, series_id, source, &remote.url).await?;
    let entries: Vec<EpisodeEntry> = selected
        .iter()
        .map(|episode| EpisodeEntry {
            url: episode.url.clone(),
            title: episode.title.clone(),
            episode_number: episode.episode_number,
            status: None,
        })
        .collect();
    let counts = queries::add_episode_entries(pool, series_id, &entries).await?;

    let mut result = SourceImportResult {
        series_id,
        series_name,
        added: counts.added,
        updated: counts.updated,
        total: counts.total,
        queued: Vec::new(),
        warnings: banner_warning.into_iter().collect(),
    };
    state.notify_library_changed();

    if !request.download {
        return Ok(result);
    }

    // Match the freshly upserted rows back to the selected page URLs so the
    // queue gets real episode ids. Walk `selected` in the order the user
    // picked them — a HashSet/DB pass would reorder the queue arbitrarily.
    let rows = queries::list_episodes(pool, series_id, None).await?;
    let by_video_id: HashMap<String, _> = rows
        .into_iter()
        .map(|row| (row.video_id.clone(), row))
        .collect();
    for episode in &selected {
        let video_id = extract_video_id(&episode.url);
        let Some(row) = by_video_id.get(&video_id) else {
            continue;
        };
        if row.status == "downloaded" {
            continue;
        }
        match enqueue_episode(state, row.id).await {
            Ok(snapshot) => result.queued.push(snapshot),
            Err(error) => result.warnings.push(format!(
                "{}: {}",
                if episode.title.trim().is_empty() {
                    video_id
                } else {
                    episode.title.clone()
                },
                error.message()
            )),
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::{ensure_source, source_infos};
    use crate::sources::{
        animecube_live, animekhor, animexin, dongsub, lmanime, luciferdonghua, wowtopix,
    };

    #[test]
    fn source_infos_offer_the_live_animecube_replacement() {
        let sources = source_infos(true);
        let cube = sources
            .iter()
            .find(|source| source.key == animecube_live::SOURCE_KEY)
            .expect("animecube entry");
        assert!(cube.available);
        assert!(!cube.note.contains("unavailable"));
    }

    #[test]
    fn source_infos_include_animekhor() {
        let sources = source_infos(true);
        let khor = sources
            .iter()
            .find(|source| source.key == animekhor::SOURCE_KEY)
            .expect("animekhor entry");
        assert!(khor.available);
        assert_eq!(khor.label, "AnimeKhor");
    }

    #[test]
    fn all_new_sources_are_allowed() {
        assert!(ensure_source("animekhor").is_ok());
        assert!(ensure_source("donghuastream").is_ok());
        assert!(ensure_source(animecube_live::SOURCE_KEY).is_ok());
        assert!(ensure_source(dongsub::SOURCE_KEY).is_ok());
        assert!(ensure_source(lmanime::SOURCE_KEY).is_ok());
        assert!(ensure_source(wowtopix::SOURCE_KEY).is_ok());
        assert!(ensure_source(luciferdonghua::SOURCE_KEY).is_ok());
        assert!(ensure_source(animexin::SOURCE_KEY).is_ok());
    }

    #[test]
    fn retired_and_unowned_sources_are_still_rejected() {
        assert!(ensure_source("animecube").is_err());
        assert!(ensure_source("youtube").is_err());
        assert!(ensure_source("streamplay").is_err());
    }
}
