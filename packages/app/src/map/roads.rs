//! The roads around a drawing, from OpenStreetMap, to align it to. Only the box around it is sent.

use serde::Deserialize;
use traced_core::track::{Waypoint, align::REACH_M};

use crate::platform;

const OVERPASS: &str = "https://overpass-api.de/api/interpreter?data=";
/// The widest box (°) asked for: a longer track's roads are too many to send.
const WIDEST: f64 = 0.3;

/// `None` when `track` is too long to ask for.
fn url(track: &[Waypoint]) -> Option<String> {
    let range = |of: fn(&Waypoint) -> f64| track.iter().map(of).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    let ((w, e), (s, n)) = (range(|p| p.x()), range(|p| p.y()));
    // As far again as a road is looked for, so that those at the edge go on.
    let (dy, dx) = (2.0 * REACH_M / 111_000.0, 2.0 * REACH_M / 111_000.0 / s.to_radians().cos());
    let ask = format!(
        "[out:json][timeout:20];way[highway][highway!~\"^(footway|steps|pedestrian|path|cycleway|bridleway|corridor|construction|proposed|elevator|platform)$\"]({:.6},{:.6},{:.6},{:.6});out geom;",
        s - dy,
        w - dx,
        n + dy,
        e + dx
    );
    let escaped: String =
        ask.bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    (e - w < WIDEST && n - s < WIDEST).then(|| format!("{OVERPASS}{escaped}"))
}

/// Each road's points around `track`; `None` if it's too long.
pub async fn roads(track: &[Waypoint]) -> Option<Result<Vec<Vec<Waypoint>>, String>> {
    let url = url(track)?;
    Some(platform::fetch(url).await.and_then(|json| parse(&json)))
}

fn parse(json: &str) -> Result<Vec<Vec<Waypoint>>, String> {
    #[derive(Deserialize)]
    struct Reply {
        elements: Vec<Way>,
    }
    #[derive(Deserialize)]
    struct Way {
        #[serde(default)]
        geometry: Vec<At>,
    }
    #[derive(Deserialize)]
    struct At {
        lat: f64,
        lon: f64,
    }
    let reply: Reply = serde_json::from_str(json).map_err(|e| e.to_string())?;
    Ok(reply.elements.into_iter().map(|way| way.geometry.into_iter().map(|p| Waypoint::new(p.lon, p.lat)).collect()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_for_the_box_around_the_track_and_no_more() {
        let asked = url(&[Waypoint::new(6.0, 49.5), Waypoint::new(6.01, 49.51)]).unwrap();
        assert!(asked.starts_with(OVERPASS) && asked.contains("way%5Bhighway%5D"), "{asked}");
        assert!(asked.contains("%2849%2E499550%2C5%2E999306%2C49%2E510450%2C6%2E010694%29"), "{asked}");
        assert!(!asked[OVERPASS.len()..].contains(['"', ' ', '[', '&']));
        assert_eq!(url(&[Waypoint::new(6.0, 49.5), Waypoint::new(6.5, 49.5)]), None);
    }

    #[tokio::test]
    #[ignore = "asks Overpass"]
    async fn real_service() {
        for preset in crate::tracks::PRESETS.iter() {
            let draft = crate::draft::Draft::from_spec(&preset.track);
            let roads = roads(&draft.waypoints).await.unwrap().unwrap();
            let (aligned, typical, most) = draft.aligned(&roads).unwrap();
            println!(
                "{} roads, {} -> {} waypoints, {typical:.1} m, {most:.1} m",
                roads.len(),
                draft.waypoints.len(),
                aligned.waypoints.len()
            );
        }
    }

    #[test]
    fn overpass_replies_parse() {
        let json = r#"{"version":0.6,"elements":[{"type":"way","id":1,"geometry":[{"lat":49.5,"lon":6.0},{"lat":49.6,"lon":6.1}]}]}"#;
        assert_eq!(parse(json), Ok(vec![vec![Waypoint::new(6.0, 49.5), Waypoint::new(6.1, 49.6)]]));
        assert!(parse("<html>busy</html>").is_err());
    }
}
