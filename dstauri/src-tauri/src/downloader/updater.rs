//! In-app yt-dlp updater.
//!
//! yt-dlp ships frequently and the bundled copy goes stale. A newer binary is
//! written to `<app_data>/bin/yt-dlp`, which `YtDlp::locate` prefers over the
//! bundled sidecar, so no restart or PATH change is needed.
//!
//! Security rules for this path are strict: it installs an executable that the
//! app runs on every download. The binary is fetched from the official release,
//! its SHA-256 is checked against the release's own checksum file, its size is
//! capped, and it is executed (`--version`) from a temporary file *before* it
//! is allowed to replace the known-good binary.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::error::AppError;

const MAX_BINARY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 64 * 1024;
const RELEASE_BASE: &str = "https://github.com/yt-dlp/yt-dlp/releases";

/// Platform asset name used by the official yt-dlp release.
fn asset_name() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "yt-dlp.exe",
        ("windows", "aarch64") => "yt-dlp_win_arm64.exe",
        ("macos", _) => "yt-dlp_macos",
        ("linux", "aarch64") | ("linux", "arm") => "yt-dlp_linux_aarch64",
        ("linux", "armv7") => "yt-dlp_linux_armv7l",
        _ => "yt-dlp_linux",
    }
}

/// Release directory URL. `TSUKI_YTDLP_VERSION` pins an exact tag; the default
/// follows `latest` but still verifies the checksum from the same release.
fn release_dir() -> String {
    match std::env::var("TSUKI_YTDLP_VERSION") {
        Ok(version) if !version.trim().is_empty() => {
            format!("{RELEASE_BASE}/download/{}", version.trim())
        }
        _ => format!("{RELEASE_BASE}/latest/download"),
    }
}

pub fn target_path(data_dir: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    };
    data_dir.join("bin").join(name)
}

fn client() -> Result<reqwest::Client, AppError> {
    reqwest::Client::builder()
        .user_agent(format!(
            "Tsuki/{}/yt-dlp-updater",
            env!("CARGO_PKG_VERSION")
        ))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|error| {
            AppError::internal_with(
                "Could not initialise the yt-dlp updater.",
                error.to_string(),
            )
        })
}

async fn fetch_limited(
    client: &reqwest::Client,
    url: &str,
    limit: u64,
    what: &str,
) -> Result<Vec<u8>, AppError> {
    let response = client.get(url).send().await.map_err(|error| {
        AppError::download_with(
            format!("Could not reach the yt-dlp {what}."),
            error.to_string(),
        )
    })?;
    let response = response.error_for_status().map_err(|error| {
        AppError::download_with(
            format!("Could not download the yt-dlp {what}."),
            error.to_string(),
        )
    })?;
    if response
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|len| len > limit)
    {
        return Err(AppError::download(format!(
            "The yt-dlp {what} is too large to trust."
        )));
    }
    let bytes = response.bytes().await.map_err(|error| {
        AppError::download_with(
            format!("Could not read the yt-dlp {what}."),
            error.to_string(),
        )
    })?;
    if bytes.is_empty() || bytes.len() as u64 > limit {
        return Err(AppError::download(format!(
            "The yt-dlp {what} had an unexpected size."
        )));
    }
    Ok(bytes.to_vec())
}

/// Find the expected SHA-256 in yt-dlp's published `SHA2-256SUMS` file.
fn expected_checksum(sums: &str, asset: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.split_once(' ')?;
        let name = name.trim().trim_start_matches('*');
        if name == asset && hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            Some(hash.to_ascii_lowercase())
        } else {
            None
        }
    })
}

fn hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Download, verify and install a newer yt-dlp. Returns its reported version.
pub async fn update_ytdlp(data_dir: &Path) -> Result<String, AppError> {
    let asset = asset_name();
    let dir = release_dir();
    let client = client()?;

    let sums = fetch_limited(
        &client,
        &format!("{dir}/SHA2-256SUMS"),
        MAX_CHECKSUM_BYTES,
        "checksum list",
    )
    .await?;
    let sums = String::from_utf8(sums)
        .map_err(|_| AppError::download("The yt-dlp checksum list was not readable text."))?;
    let expected = expected_checksum(&sums, asset).ok_or_else(|| {
        AppError::download_with(
            "The yt-dlp release did not list a checksum for this platform.",
            format!("asset {asset}"),
        )
    })?;

    let bytes = fetch_limited(
        &client,
        &format!("{dir}/{asset}"),
        MAX_BINARY_BYTES,
        "binary",
    )
    .await?;
    let actual = hex(&bytes);
    if actual != expected {
        return Err(AppError::download_with(
            "The yt-dlp update failed verification and was not installed.",
            format!("expected {expected}, got {actual}"),
        ));
    }

    let target = target_path(data_dir);
    let parent = target
        .parent()
        .ok_or_else(|| AppError::download("The app data folder has no bin directory."))?;
    std::fs::create_dir_all(parent).map_err(|error| {
        AppError::io_with(
            "Could not create the app data bin folder.",
            error.to_string(),
        )
    })?;

    // Validate before installing: nothing unverified ever replaces the binary
    // that future downloads will execute.
    let temp = parent.join(format!("yt-dlp.update-{}.tmp", std::process::id()));
    std::fs::write(&temp, &bytes).map_err(|error| {
        AppError::io_with("Could not write the yt-dlp update.", error.to_string())
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o700)).map_err(
            |error| {
                AppError::io_with(
                    "Could not make the yt-dlp update executable.",
                    error.to_string(),
                )
            },
        )?;
    }
    let version = tokio::process::Command::new(&temp)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .map_err(|error| {
            let _ = std::fs::remove_file(&temp);
            AppError::download_with(
                "The verified yt-dlp update would not run; the existing copy was kept.",
                error.to_string(),
            )
        })?;
    let version_text = String::from_utf8_lossy(&version.stdout).trim().to_string();
    if !version.status.success() || version_text.is_empty() {
        let _ = std::fs::remove_file(&temp);
        return Err(AppError::download(
            "The verified yt-dlp update did not report a version; the existing copy was kept.",
        ));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o755)).map_err(
            |error| {
                let _ = std::fs::remove_file(&temp);
                AppError::io_with("Could not finalise the yt-dlp update.", error.to_string())
            },
        )?;
    }
    std::fs::rename(&temp, &target).map_err(|error| {
        let _ = std::fs::remove_file(&temp);
        AppError::io_with("Could not install the yt-dlp update.", error.to_string())
    })?;
    Ok(version_text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_names_cover_supported_platforms() {
        assert!(!asset_name().is_empty());
    }

    #[test]
    fn override_path_lives_in_app_data() {
        let root = Path::new("/tmp/tsuki-app-data");
        let expected = if cfg!(windows) {
            root.join("bin").join("yt-dlp.exe")
        } else {
            root.join("bin").join("yt-dlp")
        };
        assert_eq!(target_path(root), expected);
    }

    #[test]
    fn checksum_lookup_accepts_both_sum_formats() {
        let sums = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa  yt-dlp_linux\n\
                    bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb *yt-dlp_macos\n";
        assert_eq!(
            expected_checksum(sums, "yt-dlp_linux"),
            Some("a".repeat(64))
        );
        assert_eq!(
            expected_checksum(sums, "yt-dlp_macos"),
            Some("b".repeat(64))
        );
        assert_eq!(expected_checksum(sums, "yt-dlp.exe"), None);
    }

    #[test]
    fn checksum_lookup_rejects_short_or_odd_hashes() {
        let sums = "abc  yt-dlp_linux\nzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz  yt-dlp_macos\n";
        assert_eq!(expected_checksum(sums, "yt-dlp_linux"), None);
        assert_eq!(expected_checksum(sums, "yt-dlp_macos"), None);
    }
}
