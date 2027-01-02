//! The app's own updates: the newer releases on the public repo, with what's new in each from the site's changelog,
//! installed by the system installer.

use std::cmp::Reverse;

use serde::Deserialize;

use crate::platform::{self, fetch};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://api.github.com/repos/tracedlaps/tracedlaps/releases?per_page=30";
const CHANGELOG: &str = "https://tracedlaps.com/changelog";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What's new, from the changelog; empty if it couldn't be fetched.
    pub changes: Vec<String>,
    pub url: String,
}

/// The releases newer than this build, newest first, with their changes in `language` (or English).
pub async fn check(language: &str) -> Result<Vec<Release>, String> {
    if cfg!(feature = "play") {
        return Ok(Vec::new());
    }
    let releases = fetch(RELEASES.into()).await?;
    // Only a nicety: the update is offered without it.
    let changelog = match fetch(format!("{CHANGELOG}/{language}.md")).await {
        Ok(md) => md,
        Err(_) => fetch(format!("{CHANGELOG}/en.md")).await.unwrap_or_default(),
    };
    newer(&releases, &changelog, VERSION)
}

/// GitHub's `releases` after `version`, newest first.
fn newer(releases: &str, changelog: &str, version: &str) -> Result<Vec<Release>, String> {
    #[derive(Deserialize)]
    struct GitHubRelease {
        tag_name: String,
        prerelease: bool,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
    }
    let releases: Vec<GitHubRelease> = serde_json::from_str(releases).map_err(|e| e.to_string())?;
    let entries = changelog::parse(changelog);
    let mut newer: Vec<_> = releases
        .into_iter()
        .filter(|r| !r.prerelease && numbers(&r.tag_name) > numbers(version))
        .filter_map(|r| {
            let url = r.assets.into_iter().find(|a| a.name.ends_with(".apk"))?.browser_download_url;
            let version = r.tag_name.trim_start_matches('v').to_string();
            let changes = entries.iter().filter(|e| e.version == version).flat_map(|e| &e.changes).map(|c| c.to_string()).collect();
            Some(Release { version, changes, url })
        })
        .collect();
    newer.sort_by_key(|r| Reverse(numbers(&r.version)));
    Ok(newer)
}

/// `v1.2.3` as numbers, to compare; a part that isn't one counts as 0.
fn numbers(version: &str) -> Vec<u32> {
    version.trim_start_matches('v').split('.').map(|n| n.parse().unwrap_or(0)).collect()
}

/// Downloads `release` and opens the system installer on it; returns once it's up.
pub async fn install(release: Release) -> Result<(), String> {
    platform::install_update(release.url).await
}

/// Why a check or install failed, for the user.
pub fn describe(error: String) -> String {
    if error == platform::OFFLINE { t!("no-internet") } else { error }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(numbers("v0.10.0") > numbers("0.9.1"));
        assert!(numbers("1.0") > numbers("0.99.99"));
        assert!(numbers("0.4.0") == numbers("v0.4.0"));
    }

    #[test]
    fn offers_newer_releases_with_their_changes() {
        let release = |tag: &str, prerelease: bool, asset: &str| {
            format!(
                r#"{{"tag_name":"{tag}","prerelease":{prerelease},"assets":[{{"name":"{asset}","browser_download_url":"https://x/{tag}"}}]}}"#
            )
        };
        let releases = [
            release("v0.9.0", false, "traced.apk"),
            release("v0.9.1", false, "traced.apk"),
            release("v0.10.0", false, "traced.apk"),
            release("v0.11.0", true, "traced.apk"),
            release("v0.12.0", false, "traced.aab"),
        ];
        let found = newer(&format!("[{}]", releases.join(",")), "## 0.10.0 - 2026-12-01\n- Faster\n", "0.9.0").unwrap();
        let release = |version: &str, changes: &[&str]| Release {
            version: version.into(),
            changes: changes.iter().map(|c| c.to_string()).collect(),
            url: format!("https://x/v{version}"),
        };
        assert_eq!(found, [release("0.10.0", &["Faster"]), release("0.9.1", &[])]);
        assert!(newer("rate limited", "", VERSION).is_err());
    }
}
