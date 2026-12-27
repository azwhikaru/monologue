//! Two-channel GitHub Releases update checker & installer launcher.
//! - `Stable`: queries `/releases/latest` (manual official releases)
//! - `Rolling`: queries `/releases/tags/rolling` (automatic `main` push builds)

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;

use crate::config::UpdateChannel;

pub const REPO_OWNER: &str = "azwhikaru";
pub const REPO_NAME: &str = "monologue";
const MIN_INSTALLER_BYTES: u64 = 64 * 1024;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppBuildInfo {
    pub version: String,
    pub git_sha: String,
    pub channel: String,
    pub build_time: String,
}

pub fn current_build_info() -> AppBuildInfo {
    AppBuildInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        git_sha: option_env!("MONOLOGUE_GIT_SHA").unwrap_or("dev").to_string(),
        channel: option_env!("MONOLOGUE_BUILD_CHANNEL")
            .unwrap_or("dev")
            .to_string(),
        build_time: option_env!("MONOLOGUE_BUILD_TIME")
            .unwrap_or("")
            .to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStatus {
    UpToDate,
    UpdateAvailable,
    NoRelease,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub status: UpdateStatus,
    pub channel: UpdateChannel,
    pub current_version: String,
    pub current_sha: String,
    pub latest_version: Option<String>,
    pub latest_sha: Option<String>,
    pub tag_name: Option<String>,
    pub published_at: Option<String>,
    pub release_url: Option<String>,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct RollingMeta {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    sha: Option<String>,
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn extract_rolling_meta(name: &str, body: &str) -> (Option<String>, Option<String>) {
    const PREFIX: &str = "<!-- monologue-meta:";
    if let Some(start) = body.find(PREFIX) {
        let rest = &body[start + PREFIX.len()..];
        if let Some(end) = rest.find("-->") {
            let json_str = rest[..end].trim();
            if let Ok(meta) = serde_json::from_str::<RollingMeta>(json_str) {
                let sha = meta
                    .sha
                    .map(|s| s.trim().chars().take(7).collect::<String>())
                    .filter(|s| !s.is_empty());
                let ver = meta
                    .version
                    .map(|s| s.trim().trim_start_matches(['v', 'V']).to_string())
                    .filter(|s| !s.is_empty());
                return (ver, sha);
            }
        }
    }

    // Fallback: extract `(abc1234)` from release title
    let mut sha = None;
    if let Some(open) = name.rfind('(') {
        if let Some(close_rel) = name[open + 1..].find(')') {
            let candidate = name[open + 1..open + 1 + close_rel].trim();
            if (7..=40).contains(&candidate.len())
                && candidate.chars().all(|c| c.is_ascii_hexdigit())
            {
                sha = Some(candidate.chars().take(7).collect::<String>());
            }
        }
    }
    (None, sha)
}

fn pick_windows_asset(assets: &[GithubAsset]) -> Option<(&str, &str)> {
    let mut msi: Option<(&str, &str)> = None;
    for asset in assets {
        let lower = asset.name.to_lowercase();
        if lower.ends_with("-setup.exe") || lower.ends_with(".exe") {
            return Some((&asset.name, &asset.browser_download_url));
        }
        if lower.ends_with(".msi") && msi.is_none() {
            msi = Some((&asset.name, &asset.browser_download_url));
        }
    }
    msi
}

fn evaluate_update(
    channel: UpdateChannel,
    local: &AppBuildInfo,
    release: &GithubRelease,
) -> UpdateCheckResult {
    let picked = pick_windows_asset(&release.assets);
    let asset_name = picked.map(|(n, _)| n.to_string());
    let download_url = picked.map(|(_, u)| u.to_string());

    match channel {
        UpdateChannel::Stable => {
            let latest_version = release
                .tag_name
                .trim()
                .trim_start_matches(['v', 'V'])
                .to_string();
            let remote_ver = parse_semver(&latest_version);
            let local_ver = parse_semver(&local.version);

            let has_update = match (local_ver, remote_ver) {
                (Some(lv), Some(rv)) => {
                    rv > lv || (local.channel == "rolling" && rv >= lv)
                }
                _ => false,
            };

            UpdateCheckResult {
                status: if has_update {
                    UpdateStatus::UpdateAvailable
                } else {
                    UpdateStatus::UpToDate
                },
                channel,
                current_version: local.version.clone(),
                current_sha: local.git_sha.clone(),
                latest_version: Some(latest_version),
                latest_sha: None,
                tag_name: Some(release.tag_name.clone()),
                published_at: release.published_at.clone(),
                release_url: release.html_url.clone(),
                download_url,
                asset_name,
            }
        }
        UpdateChannel::Rolling => {
            let (meta_ver, meta_sha) = extract_rolling_meta(
                release.name.as_deref().unwrap_or(""),
                release.body.as_deref().unwrap_or(""),
            );
            let is_same_rolling = local.channel == "rolling"
                && meta_sha
                    .as_deref()
                    .map(|s| !s.is_empty() && s.eq_ignore_ascii_case(&local.git_sha))
                    .unwrap_or(false);

            UpdateCheckResult {
                status: if is_same_rolling {
                    UpdateStatus::UpToDate
                } else {
                    UpdateStatus::UpdateAvailable
                },
                channel,
                current_version: local.version.clone(),
                current_sha: local.git_sha.clone(),
                latest_version: meta_ver.or_else(|| Some("rolling".to_string())),
                latest_sha: meta_sha,
                tag_name: Some(release.tag_name.clone()),
                published_at: release.published_at.clone(),
                release_url: release.html_url.clone(),
                download_url,
                asset_name,
            }
        }
    }
}

fn no_release_result(channel: UpdateChannel, local: &AppBuildInfo) -> UpdateCheckResult {
    UpdateCheckResult {
        status: UpdateStatus::NoRelease,
        channel,
        current_version: local.version.clone(),
        current_sha: local.git_sha.clone(),
        latest_version: None,
        latest_sha: None,
        tag_name: None,
        published_at: None,
        release_url: None,
        download_url: None,
        asset_name: None,
    }
}

fn new_curl_command() -> Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new("curl.exe");
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("curl")
    }
}

pub fn check_for_updates(channel: UpdateChannel) -> Result<UpdateCheckResult, String> {
    let local = current_build_info();
    let url = match channel {
        UpdateChannel::Stable => {
            format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest")
        }
        UpdateChannel::Rolling => {
            format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/tags/rolling")
        }
    };

    let output = new_curl_command()
        .args([
            "-sS",
            "-L",
            "--max-time",
            "15",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: Monologue-Updater",
            "-w",
            "\n%{http_code}",
            &url,
        ])
        .output()
        .map_err(|e| format!("curl failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("network error: {}", stderr.trim()));
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let (body, status_str) = match raw.rfind('\n') {
        Some(idx) => (&raw[..idx], raw[idx + 1..].trim()),
        None => ("", raw.trim()),
    };

    match status_str {
        "404" => return Ok(no_release_result(channel, &local)),
        "200" => {}
        code => return Err(format!("HTTP {code}")),
    }

    let release: GithubRelease =
        serde_json::from_str(body).map_err(|e| format!("invalid release json: {e}"))?;
    Ok(evaluate_update(channel, &local, &release))
}

fn safe_installer_filename(asset_name: Option<&str>) -> String {
    let fallback = "Monologue-Setup.exe";
    let Some(name) = asset_name else {
        return fallback.to_string();
    };
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean
    }
}

pub fn download_and_launch_installer(
    download_url: &str,
    asset_name: Option<&str>,
) -> Result<PathBuf, String> {
    let dest = std::env::temp_dir().join(safe_installer_filename(asset_name));
    let dest_str = dest.to_string_lossy().to_string();

    let output = new_curl_command()
        .args([
            "-fsSL",
            "--max-time",
            "180",
            "-H",
            "User-Agent: Monologue-Updater",
            "-o",
            &dest_str,
            download_url,
        ])
        .output()
        .map_err(|e| format!("download failed: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("download failed: {}", stderr.trim()));
    }

    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    if size < MIN_INSTALLER_BYTES {
        let _ = std::fs::remove_file(&dest);
        return Err("downloaded file is incomplete".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let path_h = HSTRING::from(dest.as_os_str());
        let res = unsafe {
            ShellExecuteW(None, w!("open"), &path_h, None, None, SW_SHOWNORMAL)
        };
        if (res.0 as isize) <= 32 {
            return Err("failed to launch installer".to_string());
        }
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(&dest)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        Command::new("xdg-open")
            .arg(&dest)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_release(tag: &str, name: &str, body: &str) -> GithubRelease {
        GithubRelease {
            tag_name: tag.to_string(),
            name: Some(name.to_string()),
            body: Some(body.to_string()),
            published_at: Some("2026-12-27T00:00:00Z".to_string()),
            html_url: Some(format!(
                "https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/tag/{tag}"
            )),
            assets: vec![
                GithubAsset {
                    name: "Monologue_0.2.0_x64_en-US.msi".to_string(),
                    browser_download_url: "https://example.com/monologue.msi".to_string(),
                },
                GithubAsset {
                    name: "Monologue_0.2.0_x64-setup.exe".to_string(),
                    browser_download_url: "https://example.com/monologue-setup.exe".to_string(),
                },
            ],
        }
    }

    #[test]
    fn parses_semver_tags() {
        assert_eq!(parse_semver("v0.2.1"), Some((0, 2, 1)));
        assert_eq!(parse_semver("1.4"), Some((1, 4, 0)));
        assert_eq!(parse_semver("2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_semver("rolling"), None);
    }

    #[test]
    fn stable_channel_compares_semver_and_allows_return_from_rolling() {
        let local_stable = AppBuildInfo {
            version: "0.1.0".into(),
            git_sha: "aaaaaaa".into(),
            channel: "stable".into(),
            build_time: String::new(),
        };
        let older = sample_release("v0.1.0", "v0.1.0", "");
        let newer = sample_release("v0.2.0", "v0.2.0", "");

        assert_eq!(
            evaluate_update(UpdateChannel::Stable, &local_stable, &older).status,
            UpdateStatus::UpToDate
        );
        assert_eq!(
            evaluate_update(UpdateChannel::Stable, &local_stable, &newer).status,
            UpdateStatus::UpdateAvailable
        );

        let local_rolling = AppBuildInfo {
            version: "0.1.0".into(),
            git_sha: "bbbbbbb".into(),
            channel: "rolling".into(),
            build_time: String::new(),
        };
        assert_eq!(
            evaluate_update(UpdateChannel::Stable, &local_rolling, &older).status,
            UpdateStatus::UpdateAvailable
        );
    }

    #[test]
    fn rolling_channel_compares_commit_sha() {
        let rel = sample_release(
            "rolling",
            "Rolling (abc1234)",
            "Auto build\n<!-- monologue-meta: {\"version\":\"0.1.0\",\"sha\":\"abc1234\"} -->",
        );

        let same = AppBuildInfo {
            version: "0.1.0".into(),
            git_sha: "ABC1234".into(),
            channel: "rolling".into(),
            build_time: String::new(),
        };
        assert_eq!(
            evaluate_update(UpdateChannel::Rolling, &same, &rel).status,
            UpdateStatus::UpToDate
        );

        let diff = AppBuildInfo {
            version: "0.1.0".into(),
            git_sha: "deadbee".into(),
            channel: "rolling".into(),
            build_time: String::new(),
        };
        let res = evaluate_update(UpdateChannel::Rolling, &diff, &rel);
        assert_eq!(res.status, UpdateStatus::UpdateAvailable);
        assert_eq!(res.latest_sha.as_deref(), Some("abc1234"));

        // Fallback title extraction when HTML comment is absent
        let title_only = sample_release("rolling", "Rolling Build (9876fed)", "no meta");
        assert_eq!(
            extract_rolling_meta(
                title_only.name.as_deref().unwrap(),
                title_only.body.as_deref().unwrap()
            )
            .1
            .as_deref(),
            Some("9876fed")
        );
    }

    #[test]
    fn picks_nsis_setup_before_msi() {
        let rel = sample_release("v0.2.0", "v0.2.0", "");
        let picked = pick_windows_asset(&rel.assets).expect("asset");
        assert_eq!(picked.0, "Monologue_0.2.0_x64-setup.exe");
    }
}
