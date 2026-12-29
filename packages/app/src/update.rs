//! The app's own updates: newer releases on the public repo, installed by the system installer.
//! A stub: the Core agent ports `packages/mobile/src/update.rs`.

// The Core agent parses release notes with it.
use changelog as _;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// What's new, from the changelog; empty if it couldn't be fetched.
    pub changes: Vec<String>,
    pub url: String,
}

/// The releases newer than this build, newest first, with their changes in `language` (or English).
pub async fn check(_language: String) -> Result<Vec<Release>, String> {
    Ok(Vec::new())
}

/// Downloads `release` and opens the system installer on it; returns once it's up.
pub async fn install(release: Release) -> Result<(), String> {
    crate::platform::install_update(release.url).await
}

/// Why a check or install failed, for the user.
pub fn describe(error: String) -> String {
    if error == crate::platform::OFFLINE { t!("no-internet") } else { error }
}
