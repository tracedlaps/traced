//! Keeping a recording alive with the screen off.

use traced_core::gps::GpsError;

use super::plugin::{Arg, Plugin};
use crate::platform::Check;

/// The foreground service and battery settings.
pub struct Background;

impl Background {
    pub fn new() -> Option<Self> {
        Some(Self)
    }

    /// Runs or stops the foreground service that keeps a recording going, and the screen on.
    pub fn set_recording(&self, recording: bool) -> Result<(), GpsError> {
        Ok(Plugin::Background.call("setRecording", &[Arg::Bool(recording)])?)
    }

    pub fn check(&self) -> Result<Check, GpsError> {
        Ok(Plugin::Background.call("check", &[])?)
    }

    /// Shows the notification dialog, if needed; blocks until it's answered.
    pub fn request_notifications(&self) -> Result<(), GpsError> {
        Ok(Plugin::Background.call("requestNotifications", &[])?)
    }
}
