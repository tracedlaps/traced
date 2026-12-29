//! What's drawn over the imagery: a track, and a driven path.

use std::sync::Arc;

use rune::{Color, LineCap, Path, Shape};
use traced_core::track::{Track, Waypoint};

use super::camera::{Camera, World, lerp, world};
use crate::{layout::Layout, theme::Palette};

/// A track's lines in world coordinates, worked out once per track.
pub struct Overlay {
    pub track: Arc<Track>,
    outline: Vec<World>,
    sectors: Vec<Vec<World>>,
    /// Ends, and whether it's a start/finish rather than a sector gate.
    gates: Vec<([World; 2], bool)>,
    arrows: Vec<Vec<World>>,
}

impl Overlay {
    pub fn new(track: &Arc<Track>) -> Self {
        let layout = Layout::new(track);
        // SVG y points down.
        let at = |x: f64, y: f64| world(track.projection.unproject(Waypoint::new(x, -y)));
        let line = |d: &str| {
            let points = Path::from_svg(d).subpaths.into_iter().flat_map(|s| s.points);
            points.map(|[x, y]| at(x.into(), y.into())).collect::<Vec<_>>()
        };
        // The layout's paths come only as markup: the outline, the sectors, then the arrows.
        let markup = layout.markup(None, None);
        let mut lines = markup.split(" d=\"").skip(1).filter_map(|s| s.split('"').next()).map(line);
        let mut outline = lines.next().unwrap_or_default();
        if markup.contains(" Z\"") {
            outline.extend(outline.first().copied());
        }
        let sectors = lines.by_ref().take(track.sectors().count()).collect();
        let arrows = lines.collect();
        let gates = layout.gates.iter().map(|&((x, y), (dx, dy), boundary)| ([at(x - dx, y - dy), at(x + dx, y + dy)], boundary));
        Self { track: track.clone(), outline, sectors, gates: gates.collect(), arrows }
    }

    pub fn shape(&self, p: &Palette, cam: &Camera) -> Shape {
        let shape = stroke(Shape::new(), cam, self.outline.iter().copied(), 8.0, p.map.faint);
        let sectors = self.sectors.iter().zip(p.sectors.iter().cycle());
        let shape = sectors.fold(shape, |s, (line, c)| stroke(s, cam, line.iter().copied(), 5.0, c.alpha(0.9)));
        let shape = self.gates.iter().fold(shape, |s, &([a, b], boundary)| {
            let (width, color) = if boundary { (4.0, p.map.dark) } else { (3.0, p.map.light) };
            s.line(cam.screen(a), cam.screen(b), width, LineCap::Butt, color)
        });
        self.arrows.iter().fold(shape, |s, line| stroke(s, cam, line.iter().copied(), 2.0, p.muted))
    }
}

/// A path driven, and how far along it the dot is.
#[derive(Default)]
pub struct Drive {
    pub path: Vec<World>,
    pub dot: Option<World>,
    /// When replaying: the index reached, between two points as the dot glides.
    pub behind: Option<f64>,
}

impl Drive {
    pub fn at(&self, i: f64) -> Option<World> {
        let a = *self.path.get(i as usize)?;
        Some(self.path.get(i as usize + 1).map_or(a, |&b| lerp(a, b, i.fract())))
    }

    pub fn shape(&self, p: &Palette, cam: &Camera, shape: Shape) -> Shape {
        let path = || self.path.iter().copied();
        let Some(behind) = self.behind else { return stroke(shape, cam, path(), 5.0, p.accent) };
        let shape = stroke(shape, cam, path(), 5.0, p.map.faint);
        stroke(shape, cam, path().take(behind as usize + 1).chain(self.at(behind)), 5.0, p.accent)
    }
}

/// The parts of `line` in view, without points too close together to tell apart.
fn stroke(mut shape: Shape, cam: &Camera, line: impl Iterator<Item = World>, width: f32, color: Color) -> Shape {
    let mut run = Vec::new();
    let mut last = None::<[f32; 2]>;
    let mut line = line.map(|w| cam.screen(w)).peekable();
    while let Some(p) = line.next() {
        if let Some(q) = last {
            if (p[0] - q[0]).hypot(p[1] - q[1]) < 1.0 && line.peek().is_some() {
                continue;
            }
            if cam.crossed(q, p) {
                if run.is_empty() {
                    run.push(q);
                }
                run.push(p);
            } else if !run.is_empty() {
                shape = shape.stroke(std::mem::take(&mut run), width, color);
            }
        }
        last = Some(p);
    }
    if run.is_empty() { shape } else { shape.stroke(run, width, color) }
}
