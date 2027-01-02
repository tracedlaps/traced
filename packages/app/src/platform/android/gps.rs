//! The phone's GPS: Fused, or `LocationManager` as fallback.

use std::{
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};

use async_stream::stream;
use futures::stream::BoxStream;
use tokio::{
    sync::{Mutex, MutexGuard, watch},
    task::spawn_blocking,
};
use traced_core::gps::{FixSource, GPSFix, GpsError, GpsStatus};
use tracing::{debug, info, warn};

use super::{
    plugin::{Arg, Plugin},
    wire::{FixDto, PermissionDto, StartOpts, StartedDto, StatusDto},
};
use crate::platform::Permission;

const DRAIN_EVERY: Duration = Duration::from_millis(100);
/// Drains between status refreshes (~1 s).
const STATUS_EVERY: u32 = 10;
/// A fix older than this drops the status back to Searching.
const FIX_STALE: Duration = Duration::from_secs(2);

static STATUS: LazyLock<watch::Sender<GpsStatus>> = LazyLock::new(watch::Sender::default);
/// Held by a running stream until its stop is done, so a new one starts only once the last has stopped the plugin.
static SESSION: Mutex<()> = Mutex::const_new(());

/// The device's GPS: the plugin's one session, so every value is the same one.
pub struct DeviceGps;

impl DeviceGps {
    pub fn new() -> Result<Self, GpsError> {
        Ok(Self)
    }

    /// The permission as it stands, without asking.
    pub fn permission(&self) -> Result<Permission, GpsError> {
        permission("checkPermissions")
    }

    /// Asks for it if needed; blocks until the user answers.
    pub fn request_permission(&self) -> Result<Permission, GpsError> {
        permission("requestPermissions")
    }

    pub fn location_enabled(&self) -> Result<bool, GpsError> {
        Ok(Plugin::Gps.call::<StatusDto>("status", &[])?.location_enabled)
    }

    /// Fixes until dropped. `force_location_manager` (dev) skips Fused.
    pub fn stream(&self, force_location_manager: bool) -> BoxStream<'static, Result<GPSFix, GpsError>> {
        Box::pin(stream! {
            let session = SESSION.lock().await;
            // The guard comes back from the blocking task, so a stream dropped mid-start still stops.
            let started = spawn_blocking(move || (Stop(Some(session)), start(force_location_manager))).await;
            let (_stop, source) = match started {
                Ok((stop, Ok(source))) => (stop, source),
                Ok((_, Err(e))) => {
                    yield Err(e);
                    return;
                }
                Err(e) => {
                    yield Err(GpsError::Unavailable(e.to_string()));
                    return;
                }
            };
            info!("GPS started: {source:?}");
            let mut last = None::<(GPSFix, Instant)>;
            for tick in 0u32.. {
                tokio::time::sleep(DRAIN_EVERY).await;
                match Plugin::Gps.call::<Vec<FixDto>>("drainFixes", &[]) {
                    Ok(fixes) => for dto in fixes {
                        // Mock locations are kept in debug builds, for testing.
                        if dto.is_mock && !cfg!(debug_assertions) {
                            continue;
                        }
                        let fix = GPSFix::from(dto);
                        debug!("fix {source:?}: {fix}");
                        last = Some((fix, Instant::now()));
                        yield Ok(fix);
                    },
                    Err(e) => yield Err(e.into()),
                }
                if tick % STATUS_EVERY == 0 {
                    match Plugin::Gps.call::<StatusDto>("status", &[]) {
                        Ok(s) => {
                            STATUS.send_replace(match last {
                                Some((fix, at)) if at.elapsed() < FIX_STALE && s.location_enabled => GpsStatus::Fixed {
                                    satellites: s.satellites_used,
                                    accuracy_m: fix.accuracy,
                                    source: s.source.map_or(source, Into::into),
                                },
                                _ => GpsStatus::Searching,
                            });
                        }
                        Err(e) => yield Err(e.into()),
                    }
                }
            }
        })
    }

    pub fn status(&self) -> watch::Receiver<GpsStatus> {
        STATUS.subscribe()
    }

    /// This app's page in the system Settings, where a blocked permission can be granted.
    pub fn open_app_settings(&self) -> Result<(), GpsError> {
        Ok(Plugin::Gps.call("openAppSettings", &[])?)
    }
}

/// Once granted, the status moves on from Disconnected.
fn permission(method: &str) -> Result<Permission, GpsError> {
    let permission = Plugin::Gps.call::<PermissionDto>(method, &[])?.into();
    if permission == Permission::Granted {
        STATUS.send_if_modified(|s| {
            let disconnected = *s == GpsStatus::Disconnected;
            if disconnected {
                *s = GpsStatus::Searching;
            }
            disconnected
        });
    }
    Ok(permission)
}

/// May wait for Play Services.
fn start(force_location_manager: bool) -> Result<FixSource, GpsError> {
    let opts = StartOpts { interval_ms: DRAIN_EVERY.as_millis() as u64, force_location_manager };
    let opts = serde_json::to_string(&opts).expect("plain struct");
    Ok(Plugin::Gps.call::<StartedDto>("start", &[Arg::Str(&opts)])?.source.into())
}

/// Stops the plugin when a stream ends or is dropped: on a thread of its own, as Android may take long
/// over it, or never answer, and saving the recording mustn't wait for that.
struct Stop(Option<MutexGuard<'static, ()>>);

impl Drop for Stop {
    fn drop(&mut self) {
        STATUS.send_replace(GpsStatus::Searching);
        let session = self.0.take();
        thread::spawn(move || {
            if let Err(e) = Plugin::Gps.call::<()>("stop", &[]) {
                warn!("GPS stop: {}", e.detail);
            }
            drop(session);
        });
    }
}
