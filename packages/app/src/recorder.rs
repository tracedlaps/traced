//! The one recording, driving or replaying, and what the screens show of it.
//! A stub: the Core agent ports `packages/mobile/src/recorder.rs`.

use std::sync::Arc;

use traced_core::{
    gps::GpsStatus,
    track::{Track, Waypoint},
};
use uuid::Uuid;

use crate::platform::Permission;

/// Why the background guide is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    Start,
    /// The last recording was killed.
    Killed,
}

#[derive(Default)]
pub struct Recorder {
    pub recording: bool,
    /// The saved recording being replayed.
    pub replaying: Option<Uuid>,
    /// The track being timed.
    pub track: Option<Arc<Track>>,
    pub status: GpsStatus,
    pub permission: Option<Permission>,
    pub guide: Option<Guide>,
}

impl Recorder {
    /// Where the phone is now, for the map's "My location".
    pub fn locate(&self) -> impl Future<Output = Option<Waypoint>> + Send + use<> {
        async { None }
    }
}
