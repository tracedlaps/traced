//! Android's side of the seam: the Kotlin plugins in `packages/app/android`, called through JNI.

use std::path::PathBuf;

use serde::de::DeserializeOwned;
use tracing::warn;

use self::plugin::{Arg, Plugin};
use super::PickedFile;

pub mod background;
pub mod gps;
pub mod imu;
mod plugin;
mod wire;

/// `fetch`'s error when the network is unreachable: the plugin's own code for it.
pub const OFFLINE: &str = "offline";
/// Whether there's a share sheet.
pub const CAN_SHARE: bool = true;

/// `Context.getFilesDir()`, where the old app's `traced.db` is.
pub fn data_dir() -> Option<PathBuf> {
    rune::android::files_dir()
}

pub fn cache_dir() -> Option<PathBuf> {
    rune::android::cache_dir()
}

/// A file another app opened or shared with Traced, once.
pub fn take_incoming() -> Option<PickedFile> {
    Plugin::Storage.call("takeIncoming", &[]).inspect_err(|e| warn!("incoming file: {}", e.detail)).ok().flatten()
}

/// Asks the user for a file; `Ok(None)` if they cancel.
pub async fn pick_file() -> Result<Option<PickedFile>, String> {
    storage("pickFile", vec![]).await
}

/// Asks where to save a copy of `path`, offering `name`; `Ok(false)` if they cancel.
pub async fn save_file(path: PathBuf, name: String) -> Result<bool, String> {
    storage("saveFile", vec![path.to_string_lossy().into(), name]).await
}

/// Opens the system share sheet for `files` (in `share_dir`); returns once it's up.
pub async fn share_files(files: Vec<PathBuf>, title: String) -> Result<(), String> {
    let paths: Vec<_> = files.iter().map(|f| f.to_string_lossy()).collect();
    storage("shareFiles", vec![paths.join("\n"), title]).await
}

/// The text at `url`; `Err(OFFLINE)` when the network is unreachable.
pub async fn fetch(url: String) -> Result<String, String> {
    storage("fetch", vec![url]).await
}

/// Downloads the APK at `url` and opens the system installer on it.
pub async fn install_update(url: String) -> Result<(), String> {
    storage("installUpdate", vec![url]).await
}

/// A storage call off the async threads: it waits for the user or the network.
async fn storage<T: DeserializeOwned + Send + 'static>(method: &'static str, args: Vec<String>) -> Result<T, String> {
    let call = move || Plugin::Storage.call(method, &args.iter().map(|a| Arg::Str(a)).collect::<Vec<_>>());
    let reply = tokio::task::spawn_blocking(call).await.map_err(|e| e.to_string())?;
    reply.map_err(|e| if e.code == OFFLINE { e.code } else { e.detail })
}
