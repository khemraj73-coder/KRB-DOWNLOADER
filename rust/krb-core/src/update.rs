// Copyright (c) 2026 Khemraj Bhattarai. All rights reserved.
//! In-app update check against GitHub Releases. No account, no telemetry:
//! one anonymous GET to the public Releases API. Offline = silently skipped.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::Duration;

pub const RELEASES_API: &str =
    "https://api.github.com/repos/khemraj73-coder/KRB-DOWNLOADER/releases?per_page=15";
pub const DOWNLOAD_PREFIX: &str =
    "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases/download/";
pub const PAGE_PREFIX: &str = "https://github.com/khemraj73-coder/KRB-DOWNLOADER/releases";
const MAX_NOTES: usize = 4000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub core: [u64; 3],
    pub pre: Vec<String>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim().trim_start_matches(['v', 'V']);
        let t = t.split('+').next()?;
        let (core, pre) = match t.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(str::to_string).collect()),
            None => (t, vec![]),
        };
        let mut nums = core.split('.').map(|n| n.parse::<u64>().ok());
        let v = [
            nums.next()??,
            nums.next().unwrap_or(Some(0))?,
            nums.next().unwrap_or(Some(0))?,
        ];
        if nums.next().is_some() {
            return None;
        }
        Some(Self { core: v, pre })
    }
    pub fn is_prerelease(&self) -> bool {
        !self.pre.is_empty()
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.pre.iter().zip(&other.pre) {
                        let o = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(x), Ok(y)) => x.cmp(&y),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            _ => a.cmp(b),
                        };
                        if o != Ordering::Equal {
                            return o;
                        }
                    }
                    self.pre.len().cmp(&other.pre.len())
                }
            })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sums_url: String,
    pub prerelease: bool,
}

/// Installer suffixes in order of preference for this OS.
pub fn preferred_suffixes(os: &str) -> &'static [&'static str] {
    match os {
        "windows" => &["-setup.exe", "_x64-setup.exe", ".exe", ".msi"],
        "macos" => &[".dmg"],
        "linux" => &[".appimage", ".deb"],
        "android" => &[".apk"],
        _ => &[],
    }
}

pub fn pick_asset<'a>(assets: &'a [GhAsset], os: &str, arch: &str) -> Option<&'a GhAsset> {
    let ok = |a: &&GhAsset| a.browser_download_url.starts_with(DOWNLOAD_PREFIX);
    for suffix in preferred_suffixes(os) {
        let matching: Vec<&GhAsset> = assets
            .iter()
            .filter(ok)
            .filter(|a| a.name.to_ascii_lowercase().ends_with(suffix))
            .collect();
        if matching.is_empty() {
            continue;
        }
        // Prefer the asset naming our architecture, then any universal one.
        let arch_names: &[&str] = match arch {
            "aarch64" => &["aarch64", "arm64", "universal"],
            "x86_64" => &["x86_64", "x64", "amd64", "universal"],
            _ => &[],
        };
        for want in arch_names {
            if let Some(a) = matching
                .iter()
                .find(|a| a.name.to_ascii_lowercase().contains(want))
            {
                return Some(a);
            }
        }
        return matching.into_iter().next();
    }
    None
}

/// Choose the newest applicable release. Prereleases are offered only to prerelease builds.
pub fn choose(
    releases: &[GhRelease],
    current: &str,
    skip: &str,
    os: &str,
    arch: &str,
) -> Option<UpdateInfo> {
    let cur = Version::parse(current)?;
    let skip = Version::parse(skip);
    let best = releases
        .iter()
        .filter(|r| !r.draft && r.html_url.starts_with(PAGE_PREFIX))
        .filter_map(|r| Version::parse(&r.tag_name).map(|v| (v, r)))
        .filter(|(v, r)| !(r.prerelease || v.is_prerelease()) || cur.is_prerelease())
        .filter(|(v, _)| *v > cur && Some(v) != skip.as_ref())
        .max_by(|a, b| a.0.cmp(&b.0))?;
    let (v, r) = best;
    let asset = pick_asset(&r.assets, os, arch);
    let sums = r
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS" && a.browser_download_url.starts_with(DOWNLOAD_PREFIX));
    let notes: String = r
        .body
        .clone()
        .unwrap_or_default()
        .chars()
        .take(MAX_NOTES)
        .collect();
    Some(UpdateInfo {
        version: format!(
            "{}.{}.{}{}",
            v.core[0],
            v.core[1],
            v.core[2],
            if v.pre.is_empty() {
                String::new()
            } else {
                format!("-{}", v.pre.join("."))
            }
        ),
        notes,
        page_url: r.html_url.clone(),
        asset_name: asset.map(|a| a.name.clone()).unwrap_or_default(),
        asset_url: asset
            .map(|a| a.browser_download_url.clone())
            .unwrap_or_default(),
        asset_size: asset.map(|a| a.size).unwrap_or(0),
        sums_url: sums
            .map(|a| a.browser_download_url.clone())
            .unwrap_or_default(),
        prerelease: r.prerelease || v.is_prerelease(),
    })
}

/// Fetch and evaluate. Short timeout so a slow network never blocks the UI.
pub async fn check(current: &str, skip: &str) -> Result<Option<UpdateInfo>> {
    let client = reqwest::Client::builder()
        .user_agent(crate::meta::USER_AGENT)
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|e| Error::Network(e.to_string()))?;
    let resp = client
        .get(RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(Error::Status(resp.status().as_u16()));
    }
    let body = resp.bytes().await?;
    let releases: Vec<GhRelease> = serde_json::from_slice(&body)?;
    Ok(choose(
        &releases,
        current,
        skip,
        std::env::consts::OS,
        std::env::consts::ARCH,
    ))
}

/// Download `SHA256SUMS` and return the expected hash for `asset_name`.
pub async fn expected_sha256(sums_url: &str, asset_name: &str) -> Result<String> {
    if !sums_url.starts_with(DOWNLOAD_PREFIX) {
        return Err(Error::Other(
            "release has no SHA256SUMS; refusing unverified installer".into(),
        ));
    }
    let client = reqwest::Client::builder()
        .user_agent(crate::meta::USER_AGENT)
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| Error::Network(e.to_string()))?;
    let text = client
        .get(sums_url)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    crate::checksum::lookup_sums(&text, asset_name)
        .ok_or_else(|| Error::Other(format!("{asset_name} is not listed in SHA256SUMS")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rel(tag: &str, pre: bool, assets: &[&str]) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            name: None,
            body: Some("notes".into()),
            html_url: format!("{PAGE_PREFIX}/tag/{tag}"),
            draft: false,
            prerelease: pre,
            assets: assets
                .iter()
                .map(|n| GhAsset {
                    name: n.to_string(),
                    browser_download_url: format!("{DOWNLOAD_PREFIX}{tag}/{n}"),
                    size: 1,
                })
                .collect(),
        }
    }

    #[test]
    fn version_ordering() {
        let v = |s| Version::parse(s).unwrap();
        assert!(v("1.0.0") > v("1.0.0-beta.2"));
        assert!(v("1.0.0-beta.10") > v("1.0.0-beta.2"));
        assert!(v("0.9.0-beta.1") > v("0.5.0"));
        assert!(v("v1.2") == v("1.2.0"));
        assert!(Version::parse("abc").is_none());
        assert!(Version::parse("1.2.3.4").is_none());
    }

    #[test]
    fn chooses_stable_for_stable_users() {
        let rels = vec![
            rel("v1.1.0-beta.1", true, &["KRB_1.1.0_x64-setup.exe"]),
            rel(
                "v1.0.1",
                false,
                &[
                    "KRB_1.0.1_x64-setup.exe",
                    "KRB_1.0.1_x64_en-US.msi",
                    "SHA256SUMS",
                ],
            ),
            rel("v0.5.0", false, &["x.exe"]),
        ];
        let u = choose(&rels, "1.0.0", "", "windows", "x86_64").unwrap();
        assert_eq!(u.version, "1.0.1");
        assert_eq!(u.asset_name, "KRB_1.0.1_x64-setup.exe");
        assert!(u.sums_url.ends_with("SHA256SUMS"));
        assert!(choose(&rels, "1.0.1", "", "windows", "x86_64").is_none());
        assert!(
            choose(&rels, "1.0.0", "1.0.1", "windows", "x86_64").is_none(),
            "skipped version"
        );
        let beta = choose(&rels, "1.0.0-beta.1", "", "windows", "x86_64").unwrap();
        assert_eq!(beta.version, "1.1.0-beta.1");
    }

    #[test]
    fn picks_platform_assets() {
        let r = rel(
            "v1.0.0",
            false,
            &[
                "a_amd64.deb",
                "a_amd64.AppImage",
                "a_aarch64.dmg",
                "a_x64.dmg",
                "a.apk",
            ],
        );
        assert_eq!(
            pick_asset(&r.assets, "linux", "x86_64").unwrap().name,
            "a_amd64.AppImage"
        );
        assert_eq!(
            pick_asset(&r.assets, "macos", "aarch64").unwrap().name,
            "a_aarch64.dmg"
        );
        assert_eq!(
            pick_asset(&r.assets, "android", "aarch64").unwrap().name,
            "a.apk"
        );
        assert!(pick_asset(&r.assets, "ios", "aarch64").is_none());
        let mut evil = r.clone();
        evil.assets[1].browser_download_url = "https://evil.example/a.AppImage".into();
        assert_eq!(
            pick_asset(&evil.assets, "linux", "x86_64").unwrap().name,
            "a_amd64.deb"
        );
    }
}
