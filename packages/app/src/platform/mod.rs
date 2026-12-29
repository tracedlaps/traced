//! What only the device can do: the same functions from `desktop.rs` and `android/`.

use std::path::PathBuf;

use serde::Deserialize;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::*;

/// A file the user picked or another app opened; on Android a copy in the app's cache.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PickedFile {
    pub name: String,
    pub path: PathBuf,
}

/// The location permission as the UI shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Granted,
    /// Not granted (yet); the next request shows the dialog.
    Denied,
    /// Denied for good: the dialog won't show again, only Settings can grant it.
    Blocked,
}

/// Whether the phone will let a recording run on in the background.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Check {
    /// A maker known to kill background apps whatever Android was told.
    pub strict: bool,
    /// Exempt from battery optimisation.
    pub exempt: bool,
    /// The last recording's process was killed.
    pub killed: bool,
    pub notifications: bool,
}
