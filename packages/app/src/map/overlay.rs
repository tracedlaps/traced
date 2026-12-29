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

/// The parts of `line` in view, without points that make no visible difference.
fn stroke(mut shape: Shape, cam: &Camera, line: impl Iterator<Item = World>, width: f32, color: Color) -> Shape {
    let mut run = Vec::new();
    let mut end = |from, to| {
        if cam.crossed(from, to) {
            if run.is_empty() {
                run.push(from);
            }
            run.push(to);
        } else if !run.is_empty() {
            shape = std::mem::take(&mut shape).stroke(std::mem::take(&mut run), width, color);
        }
    };
    let mut line = line.map(|w| cam.screen(w));
    let Some(mut from) = line.next() else { return shape };
    let (mut last, mut along) = (from, None::<[f32; 2]>);
    for p in line {
        // Straight on from `from`, give or take half a point?
        if let Some([x, y]) = along {
            let (d, step) = ([p[0] - from[0], p[1] - from[1]], [p[0] - last[0], p[1] - last[1]]);
            if (x * d[1] - y * d[0]).abs() > 0.5 || x * step[0] + y * step[1] < 0.0 {
                end(from, last);
                (from, along) = (last, None);
            }
        }
        let d = [p[0] - from[0], p[1] - from[1]];
        let length = d[0].hypot(d[1]);
        if along.is_none() && length >= 2.0 {
            along = Some(d.map(|v| v / length));
        }
        last = p;
    }
    end(from, last);
    if run.is_empty() { shape } else { shape.stroke(run, width, color) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stroke_keeps_its_course_with_few_points() {
        let cam = Camera { center: [0.5; 2], zoom: 0.0, size: [400.0; 2], covered: 0.0 };
        let points = |line: &[[f32; 2]]| {
            let shape = stroke(Shape::new(), &cam, line.iter().map(|&p| cam.world(p)), 1.0, crate::theme::DARK.accent);
            format!("{shape:?}")
        };
        let straight: Vec<_> = (0..=300).map(|i| [i as f32, 100.0]).collect();
        assert_eq!(points(&straight), points(&[[0.0, 100.0], [300.0, 100.0]]));
        let back = [&straight[..], &[[0.0, 100.0]]].concat();
        assert_eq!(points(&back), points(&[[0.0, 100.0], [300.0, 100.0], [0.0, 100.0]]));
    }
}
