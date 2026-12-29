//! SI values as the user reads them.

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
}

#[cfg(test)]
mod tests {
    use super::*;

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
