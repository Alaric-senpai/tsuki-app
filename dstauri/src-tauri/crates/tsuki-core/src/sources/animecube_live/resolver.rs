//! Resolve an animecube.live episode page to a direct playable media URL.
//!
//! Evidence captured 2026-12-06 (`research/animecube/`, decision doc
//! `dstauri/docs/decisions/animecube.md`): the public client resolves playback
//! through `GET /api/watch/<episodeCode>/sources` with an `X-Obf` header (32
//! lowercase hex chars). The response is a base64 AES-256-GCM envelope whose
//! key is `SHA-256(X-Obf)` and whose first 12 bytes are the nonce. Decrypted,
//! it lists `{platform, videoId, quality, …}` source objects.
//!
//! This is obfuscation, not authentication: the client always decrypts its own
//! response. Only third-party sources (Dailymotion today) are used; the
//! internal "Anex" player is entitlement-gated and never attempted.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::AppError;
use crate::media_ids;
use crate::sources::{ResolvedMedia, fetch_text_with_headers, is_hls_url};

use super::{BASE, SOURCE_KEY};

/// Header the browser client sends with the sources request.
pub const OBF_HEADER: &str = "X-Obf";

/// 32 lowercase hex chars. The value only salts the response key and is sent
/// back on the same request, so OS-seeded `RandomState` entropy is enough.
pub fn obf_token() -> String {
    use std::hash::{BuildHasher, Hasher};

    fn draw(salt: u64) -> u64 {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(salt);
        hasher.write_u32(std::process::id());
        hasher.finish()
    }
    format!("{:016x}{:016x}", draw(0), draw(1))
}

/// Extract the 7-char episode code from `/watch/<code>` (any query string).
pub fn episode_code(page_url: &str) -> Option<String> {
    let path = page_url.split(['?', '#']).next()?.trim_end_matches('/');
    let code = path.rsplit('/').next()?.trim();
    let valid = (5..=32).contains(&code.len())
        && code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    valid.then(|| code.to_string())
}

/// Decrypt the `{success, data:{d}}` envelope and return the source list.
pub fn decrypt_sources(body: &str, obf: &str) -> Result<Vec<Value>, AppError> {
    let payload: Value = serde_json::from_str(body).map_err(|err| {
        AppError::source_with(
            "animecube.live returned an unreadable source payload.",
            err.to_string(),
        )
    })?;
    let blob = payload
        .get("data")
        .and_then(|data| data.get("d"))
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::source_with(
                "animecube.live did not include any playback sources.",
                body.chars().take(200).collect::<String>(),
            )
        })?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(blob.trim())
        .map_err(|err| {
            AppError::source_with(
                "animecube.live returned an unreadable source payload.",
                err.to_string(),
            )
        })?;
    if bytes.len() <= 12 {
        return Err(AppError::source_with(
            "animecube.live returned a truncated source payload.",
            format!("{} bytes", bytes.len()),
        ));
    }
    let digest = Sha256::digest(obf.as_bytes());
    let cipher = Aes256Gcm::new_from_slice(&digest).expect("SHA-256 is always 32 bytes");
    let nonce = Nonce::try_from(&bytes[..12]).expect("a 12-byte nonce");
    let plain = cipher.decrypt(&nonce, &bytes[12..]).map_err(|err| {
        AppError::source_with(
            "animecube.live could not decode this episode's sources.",
            err.to_string(),
        )
    })?;
    let value: Value = serde_json::from_slice(&plain).map_err(|err| {
        AppError::source_with(
            "animecube.live returned an invalid source list.",
            err.to_string(),
        )
    })?;
    Ok(value
        .get("sources")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default())
}

/// Map one source object to a yt-dlp-friendly URL and platform name.
///
/// Inactive, superseded and internal (Anex) entries are skipped; Rumble is
/// accepted by the schema but its URL shape is unverified, so it is skipped
/// rather than guessed.
pub fn source_target(source: &Value) -> Option<(String, String)> {
    if source.get("inactive").and_then(Value::as_bool) == Some(true)
        || source.get("supersededByVideoId").is_some()
    {
        return None;
    }
    let platform = source.get("platform")?.as_str()?.trim();
    let video_id = source.get("videoId")?.as_str()?.trim();
    if video_id.is_empty() {
        return None;
    }
    match platform {
        "dailymotion" => Some((
            format!("https://www.dailymotion.com/video/{video_id}"),
            "dailymotion".to_string(),
        )),
        _ => None,
    }
}

/// Every playable target in the site's order, Dailymotion first.
pub fn playable_targets(body: &str, obf: &str) -> Result<Vec<(String, String)>, AppError> {
    let sources = decrypt_sources(body, obf)?;
    let mut targets: Vec<(String, String)> = sources.iter().filter_map(source_target).collect();
    targets.sort_by_key(|(_, platform)| platform != "dailymotion");
    Ok(targets)
}

/// Fetch the episode's sources at play/download time and pick the best target.
///
/// Resolved URLs expire, so they are never persisted.
pub async fn resolve(page_url: &str) -> Result<ResolvedMedia, AppError> {
    let code = episode_code(page_url).ok_or_else(|| {
        AppError::source_with(
            "That is not an animecube.live episode URL.",
            page_url.to_string(),
        )
    })?;
    let obf = obf_token();
    let url = format!("{BASE}/api/watch/{code}/sources");
    let body = fetch_text_with_headers(
        &url,
        &[(OBF_HEADER, obf.as_str()), ("Accept", "application/json")],
    )
    .await?;
    let (target, platform) = playable_targets(&body, &obf)?
        .into_iter()
        .next()
        .ok_or_else(|| {
            AppError::source_with(
                "animecube.live did not offer a playable source for this episode.",
                format!("{page_url} (episode {code})"),
            )
        })?;
    Ok(ResolvedMedia {
        is_hls: is_hls_url(&target),
        url: target,
        title: format!("AnimeCube episode {code}"),
        source: SOURCE_KEY.to_string(),
        video_id: media_ids::extract_video_id(page_url),
        platform,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OBF: &str = "0123456789abcdef0123456789abcdef";

    /// Build the same envelope the site sends.
    fn encrypt(payload: &Value, obf: &str) -> String {
        let digest = Sha256::digest(obf.as_bytes());
        let cipher = Aes256Gcm::new_from_slice(&digest).expect("key");
        let nonce = Nonce::try_from(&[7u8; 12][..]).expect("nonce");
        let plain = serde_json::to_vec(payload).expect("json");
        let encrypted = cipher.encrypt(&nonce, plain.as_slice()).expect("encrypt");
        let mut bytes = nonce.to_vec();
        bytes.extend_from_slice(&encrypted);
        serde_json::json!({
            "success": true,
            "data": { "d": base64::engine::general_purpose::STANDARD.encode(bytes) }
        })
        .to_string()
    }

    #[test]
    fn the_obf_token_is_32_lowercase_hex_chars() {
        let token = obf_token();
        assert_eq!(token.len(), 32);
        assert!(
            token
                .chars()
                .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase())
        );
        assert_ne!(token, obf_token());
    }

    #[test]
    fn episode_codes_are_read_from_watch_urls() {
        assert_eq!(
            episode_code("https://animecube.live/watch/kkmeusy?x=1").as_deref(),
            Some("kkmeusy")
        );
        assert_eq!(
            episode_code("https://animecube.live/watch/kkmeusy/").as_deref(),
            Some("kkmeusy")
        );
        assert_eq!(
            episode_code("https://animecube.live/title/s45n2a5c7x").as_deref(),
            Some("s45n2a5c7x")
        );
        assert_eq!(episode_code("https://animecube.live/"), None);
    }

    #[test]
    fn the_sources_envelope_decrypts_with_the_same_token() {
        let payload = serde_json::json!({
            "releaseId": "rel_1",
            "sources": [
                { "platform": "internal", "videoId": "vid", "quality": "1080p" },
                { "platform": "dailymotion", "videoId": "x9oo4ca", "quality": "4K",
                  "privateId": "k2zx20Zcy5kECWDDfzc" }
            ],
            "capability": { "accessState": "available" }
        });
        let body = encrypt(&payload, OBF);
        let targets = playable_targets(&body, OBF).expect("targets");
        assert_eq!(
            targets,
            vec![(
                "https://www.dailymotion.com/video/x9oo4ca".to_string(),
                "dailymotion".to_string()
            )]
        );
    }

    #[test]
    fn a_wrong_token_cannot_decrypt_the_envelope() {
        let body = encrypt(&serde_json::json!({"sources": []}), OBF);
        let error =
            decrypt_sources(&body, "fedcba9876543210fedcba9876543210").expect_err("wrong key");
        assert!(error.message().contains("could not decode"));
    }

    #[test]
    fn inactive_and_superseded_sources_are_skipped() {
        assert!(
            source_target(&serde_json::json!({
                "platform": "dailymotion", "videoId": "a", "inactive": true
            }))
            .is_none()
        );
        assert!(
            source_target(&serde_json::json!({
                "platform": "dailymotion", "videoId": "a", "supersededByVideoId": "b"
            }))
            .is_none()
        );
        assert!(
            source_target(&serde_json::json!({
                "platform": "internal", "videoId": "a"
            }))
            .is_none()
        );
        assert!(
            source_target(&serde_json::json!({
                "platform": "dailymotion", "videoId": "a"
            }))
            .is_some()
        );
    }
}
