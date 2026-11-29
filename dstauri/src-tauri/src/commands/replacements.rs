//! User-selected replacement links for episodes whose only player died.
//!
//! The resolver never silently swaps a Streamplay embed for a YouTube result.
//! Instead it stores ranked candidates here; the UI lists them and only an
//! explicit pick rewrites the episode URL.

use serde::Serialize;
use tauri::State;
use ts_rs::TS;
use url::Url;

use crate::db::queries::{self, NewReplacementOption};
use crate::error::AppError;
use crate::sources::streamplay;
use crate::state::AppState;

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = "../../lib/ipc/bindings/")]
pub struct ReplacementOption {
    #[ts(as = "f64")]
    pub id: i64,
    pub source_url: String,
    pub url: String,
    pub title: String,
    pub source: String,
    #[ts(as = "f64")]
    pub duration: i64,
    #[ts(as = "f64")]
    pub score: i64,
}

impl From<queries::ReplacementOptionRow> for ReplacementOption {
    fn from(row: queries::ReplacementOptionRow) -> Self {
        Self {
            id: row.id,
            source_url: row.source_url,
            url: row.url,
            title: row.title,
            source: row.source,
            duration: row.duration,
            score: row.score,
        }
    }
}

fn validate_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|_| {
        AppError::config_with(
            "That replacement link is not a valid URL.",
            format!("replacement link: {trimmed}"),
        )
    })?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(AppError::config(
            "Replacement links must use http or https.",
        ));
    }
    if streamplay::is_streamplay_media(trimmed) {
        return Err(AppError::config(
            "Streamplay links are no longer playable; choose another source.",
        ));
    }
    Ok(parsed.to_string())
}

/// Search for ranked alternatives and store them for the episode page.
#[tauri::command]
pub async fn fetch_replacement_options(
    state: State<'_, AppState>,
    source_url: String,
    title: String,
) -> Result<Vec<ReplacementOption>, AppError> {
    let candidates = streamplay::find_alternatives(&source_url, &title).await;
    let options: Vec<NewReplacementOption> = candidates
        .into_iter()
        .map(|candidate| NewReplacementOption {
            url: format!("https://www.youtube.com/watch?v={}", candidate.id),
            title: candidate.title,
            source: "youtube".to_string(),
            duration: candidate.duration,
        })
        .collect();
    queries::replace_replacement_options(state.db().pool(), &source_url, &options).await?;
    list_replacement_options(state, source_url).await
}

#[tauri::command]
pub async fn list_replacement_options(
    state: State<'_, AppState>,
    source_url: String,
) -> Result<Vec<ReplacementOption>, AppError> {
    let rows = queries::list_replacement_options(state.db().pool(), &source_url).await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Apply a stored option. Only this command changes an episode URL.
#[tauri::command]
pub async fn apply_replacement_option(
    state: State<'_, AppState>,
    option_id: i64,
) -> Result<u64, AppError> {
    let count = queries::apply_replacement_option(state.db().pool(), option_id).await?;
    state.notify_library_changed();
    Ok(count)
}

/// Add a user-provided link, then apply it as the user's explicit choice.
#[tauri::command]
pub async fn add_custom_replacement(
    state: State<'_, AppState>,
    source_url: String,
    url: String,
    title: Option<String>,
) -> Result<Vec<ReplacementOption>, AppError> {
    let url = validate_url(&url)?;
    let title = title
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "Custom replacement".to_string());
    let id = queries::add_custom_replacement(state.db().pool(), &source_url, &url, &title).await?;
    queries::apply_replacement_option(state.db().pool(), id).await?;
    state.notify_library_changed();
    list_replacement_options(state, source_url).await
}
