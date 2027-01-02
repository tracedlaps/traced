//! SI values as the user reads them.

use std::cmp::Ordering;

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

    /// The highest speed on the speedometer, once `top_ms` was driven.
    pub fn gauge(self, top_ms: f32) -> f32 {
        let scales = if self == Self::Imperial { [100.0, 160.0, 200.0] } else { [160.0, 240.0, 320.0] };
        let top = (f64::from(top_ms) * self.per_ms()) as f32;
        scales.into_iter().find(|max| top <= *max).unwrap_or(400.0)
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

    /// To a tenth, for a few metres.
    pub fn length_to_tenth(self, m: f64) -> String {
        format!("{:.1}\u{a0}{}", m * self.per_m(), self.length_unit())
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

/// `s.t` under a minute, for a sector.
pub fn sector_time(secs: f64) -> String {
    if secs < 60.0 { format!("{:.1}", (secs.max(0.0) * 10.0).floor() / 10.0) } else { lap_time(secs) }
}

/// Whether `delta` has two digits before its point: it's at its longest then.
pub fn long(d: TimeDelta) -> bool {
    (9.995..100.0).contains(&d.abs().as_seconds_f64())
}

/// Which side of the best `d` is, as told by `delta`: neither when it's 0.00.
pub fn side(d: TimeDelta) -> Ordering {
    if d.num_milliseconds().abs() < 5 { Ordering::Equal } else { d.cmp(&TimeDelta::zero()) }
}

/// Signed seconds against the best, never longer than `+00.00`; negative is ahead.
pub fn delta(d: TimeDelta) -> String {
    if side(d).is_eq() {
        return "0.00".into();
    }
    let (secs, sign) = (d.as_seconds_f64().abs(), if d < TimeDelta::zero() { '−' } else { '+' });
    if secs < 100.0 { format!("{sign}{secs:.2}") } else { format!("{sign}{secs:.0}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(lap_time(83.49), "1:23.4");
        assert_eq!(
            [-420, -5, -4, 0, 4, 5].map(|ms| delta(TimeDelta::milliseconds(ms))),
            ["−0.42", "−0.01", "0.00", "0.00", "0.00", "+0.01"]
        );
        assert_eq!((sector_time(22.29), sector_time(65.2)), ("22.2".into(), "1:05.2".into()));
    }

    #[test]
    fn the_speedometer_makes_room_for_the_top_speed() {
        assert_eq!([0.0, 44.0, 45.0, 80.0, 100.0].map(|ms| Units::Metric.gauge(ms)), [160.0, 160.0, 240.0, 320.0, 400.0]);
        assert_eq!(Units::Imperial.gauge(45.0), 160.0);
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
