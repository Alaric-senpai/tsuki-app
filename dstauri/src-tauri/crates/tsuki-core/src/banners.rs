//! Series artwork: fetching, validating, caching and inlining poster images.
//!
//! Shared by the desktop app (which inlines the cached file as a data URL) and
//! the TUI (which shows the cache path). Artwork is always best-effort: a
//! broken image must never fail an import.

use std::fs;
use std::path::{Component, Path};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqlx::SqlitePool;

use crate::db::queries;
use crate::error::AppError;

pub const MAX_BANNER_BYTES: u64 = 12 * 1024 * 1024;
const BASE64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Download a remote poster into the banner cache and attach it to a series.
///
/// Used when a series is created from an online source so the library shows
/// real artwork offline instead of the placeholder. Failures are returned so
/// the caller can log them — artwork is never worth blocking an import.
pub async fn fetch_remote_banner(
    pool: &SqlitePool,
    data_dir: &Path,
    id: i64,
    url: &str,
    source: &str,
) -> Result<bool, AppError> {
    let url = url.trim();
    if url.is_empty() || url.starts_with("data:") {
        return Ok(false);
    }

    let client = reqwest::Client::builder()
        .user_agent("Tsuki/0.1 (Donghua Stream)")
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|err| {
            AppError::source_with("Could not build the image downloader.", err.to_string())
        })?;
    let response = client.get(url).send().await.map_err(|err| {
        AppError::source_with("Could not download the series banner.", err.to_string())
    })?;
    if !response.status().is_success() {
        return Err(AppError::source_with(
            "Could not download the series banner.",
            format!("HTTP {}", response.status()),
        ));
    }

    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_lowercase();
    let extension = if content_type.contains("png") {
        "png".to_string()
    } else if content_type.contains("webp") {
        "webp".to_string()
    } else if content_type.contains("jpeg") || content_type.contains("jpg") {
        "jpg".to_string()
    } else {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        let guessed = Path::new(path)
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase();
        match guessed.as_str() {
            "jpg" | "jpeg" => "jpg".to_string(),
            "png" | "webp" => guessed,
            _ => {
                return Err(AppError::source_with(
                    "Unsupported banner image format.",
                    if content_type.is_empty() {
                        url.to_string()
                    } else {
                        content_type
                    },
                ));
            }
        }
    };

    let bytes = response.bytes().await.map_err(|err| {
        AppError::source_with("Could not read the series banner.", err.to_string())
    })?;
    if bytes.len() as u64 > MAX_BANNER_BYTES {
        return Err(AppError::io("The banner image is larger than 12 MB."));
    }

    let cache_dir = data_dir.join("cache").join("banners");
    fs::create_dir_all(&cache_dir).map_err(|err| {
        AppError::io_with(
            "Could not create the banner cache directory.",
            err.to_string(),
        )
    })?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let temp = cache_dir.join(format!(".{id}-{stamp}.{extension}"));
    fs::write(&temp, &bytes)
        .map_err(|err| AppError::io_with("Could not save the banner image.", err.to_string()))?;
    let relative = copy_banner(&temp, data_dir, id);
    let _ = fs::remove_file(&temp);
    let relative = relative?;
    queries::set_series_banner(pool, id, &relative, source).await
}

/// Validate, copy and name a banner under `<data_dir>/cache/banners`.
/// Returns the path stored in the database (relative to the data dir).
pub fn copy_banner(source: &Path, data_dir: &Path, id: i64) -> Result<String, AppError> {
    let metadata = fs::metadata(source)
        .map_err(|err| AppError::io_with("Could not read the banner image.", err.to_string()))?;
    if !metadata.is_file() {
        return Err(AppError::io("The banner must be an image file."));
    }
    if metadata.len() > MAX_BANNER_BYTES {
        return Err(AppError::io("The banner image is larger than 12 MB."));
    }
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if banner_mime_from_extension(&extension).is_none() {
        return Err(AppError::io(
            "Unsupported image format. Use a JPG, PNG or WEBP file.",
        ));
    }

    let cache_dir = data_dir.join("cache").join("banners");
    fs::create_dir_all(&cache_dir).map_err(|err| {
        AppError::io_with(
            "Could not create the banner cache directory.",
            err.to_string(),
        )
    })?;
    let target = cache_dir.join(format!("{id}.{extension}"));
    fs::copy(source, &target)
        .map_err(|err| AppError::io_with("Could not save the banner image.", err.to_string()))?;
    Ok(format!("cache/banners/{id}.{extension}"))
}

pub fn banner_data_url(data_dir: &Path, relative: &str) -> Option<String> {
    let path = Path::new(relative);
    if relative.is_empty()
        || path.is_absolute()
        || path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_lowercase)?;
    let mime = banner_mime_from_extension(&extension)?;
    let bytes = fs::read(data_dir.join(path)).ok()?;
    Some(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

fn banner_mime_from_extension(extension: &str) -> Option<&'static str> {
    match extension.to_lowercase().as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// Minimal RFC 4648 base64 encoder (no new dependency for one small helper).
fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let a = chunk[0] as u32;
        let b = chunk.get(1).copied().unwrap_or(0) as u32;
        let c = chunk.get(2).copied().unwrap_or(0) as u32;
        let packed = (a << 16) | (b << 8) | c;
        out.push(BASE64_ALPHABET[((packed >> 18) & 63) as usize] as char);
        out.push(BASE64_ALPHABET[((packed >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_ALPHABET[((packed >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_ALPHABET[(packed & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{banner_data_url, banner_mime_from_extension, base64_encode};
    use std::path::PathBuf;

    #[test]
    fn base64_handles_padding() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
    }

    #[test]
    fn banner_urls_are_limited_to_the_banner_cache() {
        let dir = PathBuf::from("/tmp/tsuki-data");
        assert!(banner_data_url(&dir, "cache/banners/1.jpg").is_none());
        assert!(banner_data_url(&dir, "../../secret.png").is_none());
        assert!(banner_data_url(&dir, "/etc/passwd").is_none());
        assert!(banner_data_url(&dir, "cache/banners/1.txt").is_none());
        assert_eq!(banner_mime_from_extension("JPEG"), Some("image/jpeg"));
    }
}
