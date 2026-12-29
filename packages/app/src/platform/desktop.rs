//! The desktop: file dialogs and HTTP; no GPS, accelerometer, background service or share sheet.

use std::{fs, path::PathBuf, time::Duration};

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
pub const CAN_SHARE: bool = false;
/// Sent with every request, as the services' usage policies ask.
const USER_AGENT: &str = concat!("Traced/", env!("CARGO_PKG_VERSION"), " (+https://tracedlaps.com)");

/// The user's data, `~/.local/share/traced`.
pub fn data_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|d| d.join("traced"))
}

pub fn cache_dir() -> Option<PathBuf> {
    dirs::cache_dir().map(|d| d.join("traced"))
}

/// A file another app opened or shared with Traced, once.
pub fn take_incoming() -> Option<PickedFile> {
    None
}

/// Asks the user for a file; `Ok(None)` if they cancel.
pub async fn pick_file() -> Result<Option<PickedFile>, String> {
    let file = rfd::AsyncFileDialog::new().pick_file().await;
    Ok(file.map(|f| PickedFile { name: f.file_name(), path: f.path().into() }))
}

/// Asks where to save a copy of `path`, offering `name`; `Ok(false)` if they cancel.
pub async fn save_file(path: PathBuf, name: String) -> Result<bool, String> {
    match rfd::AsyncFileDialog::new().set_file_name(&name).save_file().await {
        Some(to) => fs::copy(&path, to.path()).map(|_| true).map_err(|e| e.to_string()),
        None => Ok(false),
    }
}

/// Opens the system share sheet for `files` (in `share_dir`); returns once it's up.
pub async fn share_files(_files: Vec<PathBuf>, _title: String) -> Result<(), String> {
    Err("sharing is only on Android".into())
}

/// The text at `url`; `Err(OFFLINE)` when the network is unreachable.
pub async fn fetch(url: String) -> Result<String, String> {
    let get = move || {
        let agent = ureq::Agent::config_builder().user_agent(USER_AGENT).timeout_global(Some(Duration::from_secs(20)));
        let response = ureq::Agent::from(agent.build()).get(&url).call();
        response.and_then(|mut r| r.body_mut().read_to_string()).map_err(|e| match e {
            ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => OFFLINE.into(),
            e => e.to_string(),
        })
    };
    tokio::task::spawn_blocking(get).await.map_err(|e| e.to_string())?
}

/// Downloads the APK at `url` and opens the system installer on it.
pub async fn install_update(_url: String) -> Result<(), String> {
    Err("updates are only on Android".into())
}

pub mod gps {
    use super::*;
    use crate::platform::Permission;

    /// The device's GPS. There's none here, so no value of it exists: the mock drives instead.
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

    /// The accelerometer: none here.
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

    /// The foreground service and battery settings: none here.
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

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    #[test]
    fn fetch_reads_text_and_says_when_offline() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/en.md", server.local_addr().unwrap());
        let served = thread::spawn(move || {
            let (mut stream, _) = server.accept().unwrap();
            let mut request = [0; 1024];
            let n = stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi").unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        assert_eq!(futures::executor::block_on(run(url)), Ok("hi".into()));
        assert!(served.join().unwrap().contains(USER_AGENT));
        // The server is gone: the connection is refused.
        assert_eq!(futures::executor::block_on(run("http://127.0.0.1:1/".into())), Err(OFFLINE.into()));
    }

    /// `fetch` on the app's runtime.
    async fn run(url: String) -> Result<String, String> {
        crate::bg::spawn(fetch(url)).await.unwrap()
    }
}
