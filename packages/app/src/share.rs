//! A track's shareable card: an SVG, rasterised to a PNG for the in-app preview and for sharing.

use std::sync::Arc;

use resvg::{tiny_skia::Pixmap, usvg};
use traced_core::track::Track;

use crate::{theme, track_view::Drawing};

const W: f64 = 1080.0;
const H: f64 = 1350.0;
const FONT: &str = "Barlow Semi Condensed";
/// The map's box: x, y, width, height.
const MAP: [f64; 4] = [80.0, 220.0, 920.0, 780.0];

/// Portrait (1080×1350) and self-contained, the map's strokes in the map's own units.
/// `stats` are up to three (label, value, accent) columns, already formatted.
pub fn card_svg(track: &Arc<Track>, stats: &[(String, String, bool)]) -> String {
    let drawing = Drawing::of(track);
    let layout = &drawing.layout;
    let [x, y, w, h] = layout.view_box;
    let [mx, my, mw, mh] = MAP;
    // Map units per card pixel, as the map is fitted into its box.
    let px = (w / mw).max(h / mh);
    let c = &theme::DARK.share;
    let [bg, muted, fg, accent_fill, outline] = [c.bg, c.muted, c.fg, c.accent, c.outline].map(|c| c.hex());
    let line = theme::DARK.track.hex();
    let map = (0..4).fold(layout.markup(None, Some(layout.gate_half())), |m, k| m.replace(&format!("var(--sector-{k})"), &line));
    let name = esc(&track.name);
    let name_size = (1900.0 / track.name.chars().count().max(1) as f64).min(84.0);
    // What's accented leads, and larger.
    let (first, rest): (Vec<_>, Vec<_>) = stats.iter().partition(|s| s.2);
    let label = |x: f64, s: &str| format!(r#"<text x="{x}" y="1095" font-size="44" fill="{muted}">{}</text>"#, esc(s));
    let first = first.iter().map(|(name, value, _)| {
        label(mx, name) + &format!(r#"<text x="{mx}" y="1230" font-size="136" fill="{accent_fill}">{}</text>"#, esc(value))
    });
    let from = if first.len() > 0 { 600.0 } else { mx };
    let rest = rest.iter().zip([from, from + 240.0]).map(|((name, value, _), x)| {
        label(x, name) + &format!(r#"<text x="{x}" y="1180" font-size="72" fill="{fg}">{}</text>"#, esc(value))
    });
    let stats = first.chain(rest).collect::<String>();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" class="traced-card" viewBox="0 0 {W} {H}" font-family="'{FONT}', sans-serif" font-weight="600">
<style>.traced-card .outline, .traced-card .sector {{ fill: none; stroke-linejoin: round; stroke-linecap: round }}
.traced-card .outline {{ stroke: {outline}; stroke-width: {o} }}
.traced-card .sector {{ stroke-width: {s} }}
.traced-card .gate {{ stroke: {fg}; stroke-linecap: round; stroke-width: {g} }}
.traced-card .gate.boundary {{ stroke-width: {b} }}
.traced-card .arrow {{ display: none }}</style>
<rect width="{W}" height="{H}" fill="{bg}"/>
<text x="{mx}" y="140" font-size="{name_size:.0}" fill="{fg}">{name}</text>
<svg x="{mx}" y="{my}" width="{mw}" height="{mh}" viewBox="{x} {y} {w} {h}">{map}</svg>{stats}
<text x="{mx}" y="1305" font-size="40" fill="{muted}">tracedlaps.com</text></svg>"#,
        o = 30.0 * px,
        s = 18.0 * px,
        g = 8.0 * px,
        b = 13.0 * px,
    )
}

/// `svg` (a `card_svg`) as a PNG, in the bundled font: Android has no system fonts resvg can reach.
pub fn card_png(svg: &str) -> Result<Vec<u8>, String> {
    let mut opt = usvg::Options { font_family: FONT.into(), ..Default::default() };
    Arc::make_mut(&mut opt.fontdb).load_font_data(theme::SHARE_FONT.to_vec());
    let tree = usvg::Tree::from_str(svg, &opt).map_err(|e| e.to_string())?;
    let size = tree.size().to_int_size();
    let mut pixmap = Pixmap::new(size.width(), size.height()).ok_or("empty card")?;
    resvg::render(&tree, Default::default(), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracks::PRESETS;

    #[test]
    fn presets_render_to_png() {
        for (i, p) in PRESETS.iter().enumerate() {
            let track = Arc::new(p.track.clone().build().unwrap());
            let stats = [("Length", "856 m", false), ("Sectors", "3", false), ("Best lap", "0:52.3", true)]
                .map(|(l, v, a)| (l.into(), v.into(), a));
            let png = card_png(&card_svg(&track, &stats[..2 + (i == 0) as usize])).unwrap();
            assert_eq!(png[..8], *b"\x89PNG\r\n\x1a\n");
            // IHDR's width and height, big-endian.
            assert_eq!(png[16..24], [0, 0, 4, 56, 0, 0, 5, 70]);
            if let Ok(dir) = std::env::var("CARD_DIR") {
                std::fs::write(format!("{dir}/card_{i}.png"), png).unwrap();
            }
        }
    }
}
