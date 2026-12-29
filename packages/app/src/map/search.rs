//! Places and streets by name, from Nominatim.

use serde::Deserialize;
use serde_json::from_str;
use traced_core::track::Waypoint;

use crate::platform;

const NOMINATIM: &str = "https://nominatim.openstreetmap.org";

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub at: Waypoint,
}

/// Up to five places called `query`.
pub async fn places(query: String) -> Result<Vec<Place>, String> {
    let query: String = query.bytes().map(|b| format!("%{b:02X}")).collect();
    parse(&platform::fetch(format!("{NOMINATIM}/search?format=json&limit=5&q={query}")).await?)
}

fn parse(json: &str) -> Result<Vec<Place>, String> {
    #[derive(Deserialize)]
    struct Hit {
        display_name: String,
        lat: String,
        lon: String,
    }
    let hits: Vec<Hit> = from_str(json).map_err(|e| e.to_string())?;
    let place = |h: Hit| Some(Place { at: Waypoint::new(h.lon.parse().ok()?, h.lat.parse().ok()?), name: h.display_name });
    Ok(hits.into_iter().filter_map(place).collect())
}

/// The name of the street (else the place) at `p`, to call a recorded track.
pub async fn street_at(p: Waypoint) -> Option<String> {
    let url = format!("{NOMINATIM}/reverse?format=jsonv2&zoom=17&lat={}&lon={}", p.y(), p.x());
    street(&platform::fetch(url).await.ok()?)
}

fn street(json: &str) -> Option<String> {
    let reply: serde_json::Value = from_str(json).ok()?;
    let name = [&reply["address"]["road"], &reply["name"]].into_iter().find_map(|v| v.as_str())?;
    (!name.is_empty()).then(|| name.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nominatims_replies_parse() {
        let hits = r#"[{"display_name":"Mondercange, Luxembourg","lat":"49.5","lon":"5.98","extra":1}]"#;
        let place = Place { name: "Mondercange, Luxembourg".into(), at: Waypoint::new(5.98, 49.5) };
        assert_eq!(parse(hits), Ok(vec![place]));
        assert_eq!(parse("[]"), Ok(vec![]));
        assert!(parse("<html>").is_err());

        assert_eq!(street(r#"{"name":"Kart","address":{"road":"Rue de Limpach"}}"#).as_deref(), Some("Rue de Limpach"));
        assert_eq!(street(r#"{"name":"Kart","address":{}}"#).as_deref(), Some("Kart"));
        assert_eq!(street(r#"{"name":"","address":{}}"#), None);
        assert_eq!(street(r#"{"error":"Unable to geocode"}"#), None);
    }
}
