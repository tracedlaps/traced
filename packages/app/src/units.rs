//! SI values as the user reads them.

use chrono::TimeDelta;
use traced_core::track::Track;

use crate::prefs::choice;

choice!(Units { Metric = "metric", Imperial = "imperial" } "units" in units);

impl Units {
    /// km/h or mph in one m/s.
    pub fn per_ms(self) -> f64 {
        if self == Self::Imperial { 2.236_936 } else { 3.6 }
    }

    /// Whole km/h or mph.
    pub fn speed_value(self, ms: impl Into<f64>) -> String {
        format!("{:.0}", ms.into() * self.per_ms())
    }

    pub fn speed_unit(self) -> &'static str {
        if self == Self::Imperial { "mph" } else { "km/h" }
    }

    pub fn speed(self, ms: impl Into<f64>) -> String {
        format!("{} {}", self.speed_value(ms), self.speed_unit())
    }

    /// A drive's distance: km or mi, to 2 places.
    pub fn distance(self, m: impl Into<f64>) -> String {
        let m = m.into();
        match self {
            Self::Metric => format!("{:.2} km", m / 1000.0),
            Self::Imperial => format!("{:.2} mi", m / 1609.344),
        }
    }

    /// m or ft in one metre.
    pub fn per_m(self) -> f64 {
        if self == Self::Imperial { 3.280_84 } else { 1.0 }
    }

    pub fn length_unit(self) -> &'static str {
        if self == Self::Imperial { "ft" } else { "m" }
    }

    /// A track's or gate's length: whole m or ft.
    pub fn length(self, m: impl Into<f64>) -> String {
        format!("{:.0} {}", m.into() * self.per_m(), self.length_unit())
    }

    /// `track`'s timed length and how many sectors it has.
    pub fn track(self, track: &Track) -> String {
        format!("{} · {}", self.length(timed(track)), t!("sector-count", count: track.sectors().count()))
    }
}

/// The metres of `track` that are timed: start to finish, or a lap.
pub fn timed(track: &Track) -> f64 {
    track.sectors().map(|sector| sector.length).sum()
}

/// `m:ss.t`, cut off rather than rounded.
pub fn lap_time(secs: f64) -> String {
    let tenths = (secs.max(0.0) * 10.0) as u64;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// Signed seconds against the best; negative is ahead.
pub fn delta(d: TimeDelta) -> String {
    format!("{:+.2}", d.as_seconds_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(lap_time(83.49), "1:23.4");
        assert_eq!(delta(TimeDelta::milliseconds(-420)), "-0.42");
    }

    #[test]
    fn converts_from_si() {
        assert_eq!(Units::Metric.speed(20.0), "72 km/h");
        assert_eq!(Units::Imperial.speed(20.0), "45 mph");
        assert_eq!(Units::Metric.distance(1609.344), "1.61 km");
        assert_eq!(Units::Imperial.distance(1609.344), "1.00 mi");
        assert_eq!(Units::Metric.length(100.0), "100 m");
        assert_eq!(Units::Imperial.length(100.0), "328 ft");
    }
}
