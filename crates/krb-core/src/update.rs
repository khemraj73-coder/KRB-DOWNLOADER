// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Khemraj Bhattarai — KRB

//! Update checker (Python `updater.py` parity): version parse/compare and
//! GitHub release parsing/asset picking.
//!
//! Deliberately check-only: nothing here downloads or installs an update.
//! Auto-install stays disabled until releases are signed and verified;
//! the UI may only show the release page / asset link to the user.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

pub const UPDATE_REPO: &str = "khemraj73-coder/KRB-DOWNLOADER";
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/khemraj73-coder/KRB-DOWNLOADER/releases/latest";
pub const RELEASES_PAGE: &str = "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/latest";
const ASSET_URL_PREFIX: &str = "https://github.com/khemraj73-coder/KRB-DOWNLOADER/";
const MAX_NOTES_CHARS: usize = 600;

/// Semver-ish version: `v1.2.3`, `1.2`, `1.2.3-beta.1`, `1.2.3+build`.
/// A release outranks its own prereleases (`1.2.3` > `1.2.3-beta.1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub parts: [u64; 3],
    pub prerelease: Option<String>,
}

pub fn parse_version(text: &str) -> Option<Version> {
    let s = text.trim().strip_prefix(['v', 'V']).unwrap_or(text.trim());
    if s.is_empty() {
        return None;
    }
    let (core_and_pre, _build) = match s.split_once('+') {
        Some((a, b)) if !b.is_empty() => (a, Some(b)),
        Some(_) => return None,
        None => (s, None),
    };
    let (core, prerelease) = match core_and_pre.split_once('-') {
        Some((a, b)) if !b.is_empty() => (a, Some(b.to_string())),
        Some(_) => return None,
        None => (core_and_pre, None),
    };
    let mut parts = [0u64; 3];
    let mut count = 0usize;
    for piece in core.split('.') {
        if count >= 3 || piece.is_empty() || !piece.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        parts[count] = piece.parse().ok()?;
        count += 1;
    }
    if count == 0 {
        return None;
    }
    Some(Version { parts, prerelease })
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.parts.cmp(&other.parts) {
            Ordering::Equal => match (&self.prerelease, &other.prerelease) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => cmp_prerelease(a, b),
            },
            ord => ord,
        }
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Semver prerelease comparison: dot identifiers, numeric < alphanumeric,
/// numeric compared numerically, shorter list is smaller when prefix-equal.
fn cmp_prerelease(a: &str, b: &str) -> Ordering {
    let (mut ai, mut bi) = (a.split('.'), b.split('.'));
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(new), Some(old)) => new > old,
        _ => false,
    }
}

/// Installer suffix preference per platform (Python parity).
pub fn preferred_suffixes(platform: &str) -> &'static [&'static str] {
    match platform {
        "windows" => &["-setup.exe", ".exe", ".msi"],
        "macos" | "darwin" => &[".dmg", ".pkg"],
        _ => &[".appimage", ".deb", ".rpm", ".tar.gz"],
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ReleaseAsset {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GithubRelease {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    pub asset_name: String,
    pub asset_url: String,
}

/// Pick the direct installer asset for `platform`, or `None`.
/// Only assets hosted under this repository on github.com are eligible;
/// checksum/signature/source assets never match an installer suffix.
pub fn pick_asset<'a>(assets: &'a [ReleaseAsset], platform: &str) -> Option<&'a ReleaseAsset> {
    for suffix in preferred_suffixes(platform) {
        for asset in assets {
            if asset.name.to_ascii_lowercase().ends_with(suffix)
                && asset.browser_download_url.starts_with(ASSET_URL_PREFIX)
            {
                return Some(asset);
            }
        }
    }
    None
}

/// Evaluate a parsed GitHub release against the running version.
/// Returns `Some` only for a non-draft, non-prerelease, strictly newer tag.
pub fn evaluate_release(
    release: &GithubRelease,
    current: &str,
    platform: &str,
) -> Option<UpdateInfo> {
    if release.draft || release.prerelease {
        return None;
    }
    if !is_newer(&release.tag_name, current) {
        return None;
    }
    let page_url = if release.html_url.starts_with(ASSET_URL_PREFIX) {
        release.html_url.clone()
    } else {
        RELEASES_PAGE.to_string()
    };
    let notes_full = release.body.as_deref().unwrap_or("");
    let notes_head = notes_full.split("\n\n---").next().unwrap_or("").trim();
    let notes: String = notes_head.chars().take(MAX_NOTES_CHARS).collect();
    let asset = pick_asset(&release.assets, platform);
    Some(UpdateInfo {
        version: release
            .tag_name
            .trim()
            .trim_start_matches(['v', 'V'])
            .to_string(),
        notes,
        page_url,
        asset_name: asset.map(|a| a.name.clone()).unwrap_or_default(),
        asset_url: asset
            .map(|a| a.browser_download_url.clone())
            .unwrap_or_default(),
    })
}

/// Parse raw GitHub API JSON and evaluate it in one step.
pub fn evaluate_release_json(json: &str, current: &str, platform: &str) -> Option<UpdateInfo> {
    let release: GithubRelease = serde_json::from_str(json).ok()?;
    evaluate_release(&release, current, platform)
}

pub fn current_platform() -> &'static str {
    std::env::consts::OS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_compares_versions() {
        assert!(is_newer("v2.3.0", "2.2.0"));
        assert!(is_newer("2.2.1", "v2.2.0"));
        assert!(!is_newer("v2.2.0", "2.2.0"));
        assert!(!is_newer("v2.1.9", "2.2.0"));
        assert!(is_newer("v2.2", "2.1.9"));
        assert!(parse_version("not-a-version").is_none());
        assert!(parse_version("v1.2.3.4").is_none());
        assert!(parse_version("").is_none());
    }

    #[test]
    fn prerelease_ordering_follows_semver() {
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer("1.0.0-beta.1", "1.0.0"));
        assert!(is_newer("1.0.0-beta.2", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.2"));
        assert!(is_newer("1.0.0+build5", "0.9.9"));
        assert!(!is_newer("1.0.0+build5", "1.0.0"));
    }

    fn release_json(tag: &str, draft: bool, prerelease: bool) -> String {
        format!(
            r#"{{"tag_name":"{tag}","html_url":"https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/tag/{tag}",
                 "body":"Notes here\n\n---\nfooter","draft":{draft},"prerelease":{prerelease},
                 "assets":[
                   {{"name":"SHA256SUMS.txt","browser_download_url":"https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/download/{tag}/SHA256SUMS.txt"}},
                   {{"name":"krb-downloader-linux-x64.AppImage","browser_download_url":"https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/download/{tag}/krb-downloader-linux-x64.AppImage"}},
                   {{"name":"krb-downloader-setup.exe","browser_download_url":"https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/download/{tag}/krb-downloader-setup.exe"}},
                   {{"name":"evil.exe","browser_download_url":"https://evil.example/evil.exe"}}
                 ]}}"#
        )
    }

    #[test]
    fn picks_platform_asset_and_trims_notes() {
        let info =
            evaluate_release_json(&release_json("v2.3.0", false, false), "2.2.0", "linux").unwrap();
        assert_eq!(info.version, "2.3.0");
        assert_eq!(info.notes, "Notes here");
        assert_eq!(info.asset_name, "krb-downloader-linux-x64.AppImage");
        let win = evaluate_release_json(&release_json("v2.3.0", false, false), "2.2.0", "windows")
            .unwrap();
        assert_eq!(win.asset_name, "krb-downloader-setup.exe");
        // macOS has no matching asset: still reports the update, empty asset.
        let mac =
            evaluate_release_json(&release_json("v2.3.0", false, false), "2.2.0", "macos").unwrap();
        assert_eq!(mac.asset_name, "");
    }

    #[test]
    fn rejects_draft_prerelease_old_and_garbage() {
        assert!(
            evaluate_release_json(&release_json("v9.0.0", true, false), "2.2.0", "linux").is_none()
        );
        assert!(
            evaluate_release_json(&release_json("v9.0.0", false, true), "2.2.0", "linux").is_none()
        );
        assert!(
            evaluate_release_json(&release_json("v2.2.0", false, false), "2.2.0", "linux")
                .is_none()
        );
        assert!(evaluate_release_json("not json", "2.2.0", "linux").is_none());
        assert!(evaluate_release_json("{}", "2.2.0", "linux").is_none());
    }
}
