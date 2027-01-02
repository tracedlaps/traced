mod backup;
mod capture;
mod editor;
mod guide;
mod history;
mod icons;
mod lap_chart;
mod live;
mod onboarding;
mod record;
mod results;
mod settings;
mod share;
mod shell;
pub(crate) mod track_map;
mod update;

pub use capture::RecordTrack;
pub use editor::{EditTrack, Import, NewTrack};
pub use history::{History, SavedResults};
pub use live::Live;
pub use onboarding::{Onboarded, Onboarding};
pub use record::{Speedometer, Tracks};
pub use results::Results;
pub use settings::Settings;
pub use share::ShareTrack;
pub use shell::Shell;
use chrono::TimeDelta;
use dioxus::prelude::*;
use dioxus_i18n::t;
use traced_core::gps::{GpsError, GpsStatus};
pub(crate) use ui::editor::timed_m;

use crate::units::Units;

/// Why the GPS couldn't start, for the user.
fn refusal(e: GpsError) -> String {
    match e {
        GpsError::PermissionDenied => t!("gps-permission-denied"),
        GpsError::LocationDisabled => t!("gps-location-disabled"),
        GpsError::DeviceNotFound => t!("gps-no-device"),
        GpsError::Unavailable(detail) => t!("gps-unavailable", detail: detail),
    }
}

/// `m:ss.t`, the one format for every lap, split and clock.
pub(crate) fn lap_time(secs: f64) -> String {
    let tenths = (secs.max(0.0) * 10.0).floor() as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Signed seconds against the best: green when ahead (negative), red when behind.
#[component]
fn Delta(delta: TimeDelta) -> Element {
    let secs = delta.as_seconds_f64();
    rsx! {
        span { class: if secs < 0.0 { "delta ahead" } else { "delta behind" }, "{secs:+.2}" }
    }
}

fn gps_status(status: Option<GpsStatus>) -> String {
    match status {
        None | Some(GpsStatus::Disconnected) => t!("gps-off"),
        Some(GpsStatus::Connecting) => t!("gps-connecting"),
        Some(GpsStatus::Searching) => t!("gps-no-fix"),
        Some(GpsStatus::Fixed { satellites, accuracy_m, source }) => {
            t!("gps-fix", source: format!("{source:?}"), satellites: satellites, accuracy: Units::current().length(accuracy_m))
        }
    }
}
