//! The Android side of the seam: a stub with the real signatures. The Android agent owns this directory.

use std::path::PathBuf;

use futures::stream::BoxStream;
use tokio::sync::watch;
use traced_core::{
    gps::{GPSFix, GpsError, GpsStatus},
    imu::ImuSample,
};

use super::PickedFile;

/// `fetch`'s error when the network is unreachable.
pub const OFFLINE: &str = "offline";
/// Whether there's a share sheet.
pub const CAN_SHARE: bool = true;
const STUB: &str = "not on Android yet";

/// `Context.getFilesDir()`, where the old app's `traced.db` is.
pub fn data_dir() -> Option<PathBuf> {
    rune::__android::files_dir()
}

pub fn cache_dir() -> Option<PathBuf> {
    rune::__android::cache_dir()
}

/// A file another app opened or shared with Traced, once.
pub fn take_incoming() -> Option<PickedFile> {
    None
}

/// Asks the user for a file; `Ok(None)` if they cancel.
pub async fn pick_file() -> Result<Option<PickedFile>, String> {
    Err(STUB.into())
}

/// Asks where to save a copy of `path`, offering `name`; `Ok(false)` if they cancel.
pub async fn save_file(_path: PathBuf, _name: String) -> Result<bool, String> {
    Err(STUB.into())
}

/// Opens the system share sheet for `files` (in `share_dir`); returns once it's up.
pub async fn share_files(_files: Vec<PathBuf>, _title: String) -> Result<(), String> {
    Err(STUB.into())
}

/// The text at `url`; `Err(OFFLINE)` when the network is unreachable.
pub async fn fetch(_url: String) -> Result<String, String> {
    Err(STUB.into())
}

/// Downloads the APK at `url` and opens the system installer on it.
pub async fn install_update(_url: String) -> Result<(), String> {
    Err(STUB.into())
}

pub mod gps {
    use super::*;
    use crate::platform::Permission;

    /// The device's GPS.
    pub enum DeviceGps {}

    impl DeviceGps {
        pub fn new() -> Result<Self, GpsError> {
            Err(GpsError::DeviceNotFound)
        }

        /// The permission as it stands, without asking.
        pub fn permission(&self) -> Result<Permission, GpsError> {
            match *self {}
        }

        /// Asks for it if needed; blocks until the user answers.
        pub fn request_permission(&self) -> Result<Permission, GpsError> {
            match *self {}
        }

        pub fn location_enabled(&self) -> Result<bool, GpsError> {
            match *self {}
        }

        pub fn stream(&self, _force_location_manager: bool) -> BoxStream<'static, Result<GPSFix, GpsError>> {
            match *self {}
        }

        pub fn status(&self) -> watch::Receiver<GpsStatus> {
            match *self {}
        }

        pub fn open_app_settings(&self) -> Result<(), GpsError> {
            match *self {}
        }
    }
}

pub mod imu {
    use super::*;

    /// The accelerometer.
    pub enum DeviceImu {}

    impl DeviceImu {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn stream(&self) -> BoxStream<'static, ImuSample> {
            match *self {}
        }
    }
}

pub mod background {
    use super::*;
    use crate::platform::Check;

    /// The foreground service and battery settings.
    pub enum Background {}

    impl Background {
        pub fn new() -> Option<Self> {
            None
        }

        /// Runs or stops the foreground service that keeps a recording going.
        pub fn set_recording(&self, _recording: bool) -> Result<(), GpsError> {
            match *self {}
        }

        pub fn check(&self) -> Result<Check, GpsError> {
            match *self {}
        }

        pub fn request_notifications(&self) -> Result<(), GpsError> {
            match *self {}
        }
    }
}
