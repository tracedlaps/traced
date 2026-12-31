//! What's drawn over the imagery: a track, and a driven path.

use std::sync::Arc;

use rune::{Color, LineCap, Path, Shape, StrokeStyle};
use traced_core::track::{Track, Waypoint};

use super::camera::{Camera, World, lerp, world};
use crate::{theme::Palette, track_view::Drawing};

/// A track's lines in world coordinates, worked out once per track.
pub struct Overlay {
    pub track: Arc<Track>,
    pub outline: Vec<World>,
    sectors: Vec<Vec<World>>,
    /// Ends, and whether it's a start/finish rather than a sector gate.
    gates: Vec<([World; 2], bool)>,
    arrows: Vec<Vec<World>>,
}

impl Overlay {
    pub fn new(track: &Arc<Track>) -> Self {
        let d = Drawing::of(track);
        // SVG y points down.
        let at = |x: f64, y: f64| world(track.projection.unproject(Waypoint::new(x, -y)));
        let line = |path: &Path| {
            let points = path.subpaths.iter().flat_map(|s| s.points.iter().chain(s.points.first().filter(|_| s.closed)));
            points.map(|&[x, y]| at(x.into(), y.into())).collect::<Vec<_>>()
        };
        let gates = d.layout.gates.iter().map(|&((x, y), (dx, dy), boundary)| ([at(x - dx, y - dy), at(x + dx, y + dy)], boundary));
        Self {
            track: track.clone(),
            outline: line(&d.outline),
            sectors: d.sectors.iter().map(line).collect(),
            gates: gates.collect(),
            arrows: d.arrows.iter().map(line).collect(),
        }
    }

    pub fn shape(&self, p: &Palette, cam: &Camera) -> Shape {
        let shape = stroke(Shape::new(), cam, self.outline.iter().copied(), 8.0, p.map.faint);
        let shape = self.sectors.iter().fold(shape, |s, line| stroke(s, cam, line.iter().copied(), 5.0, p.map.light));
        let shape = self.gates.iter().fold(shape, |s, &([a, b], boundary)| {
            let line = |s: Shape, width, color| s.line(cam.screen(a), cam.screen(b), width, LineCap::Butt, color);
            // Edged, to show on dark ground too.
            if boundary { line(line(s, 8.0, p.map.light), 4.0, p.map.dark) } else { line(s, 3.0, p.map.light) }
        });
        self.arrows.iter().fold(shape, |s, line| stroke(s, cam, line.iter().copied(), 2.0, p.muted))
    }
}

/// A path driven, and how far along it the dot is.
#[derive(Default)]
pub struct Drive {
    pub path: Vec<World>,
    /// Drawn dotted.
    pub dotted: bool,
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
        if self.dotted {
            let points: Vec<_> = path().map(|w| cam.screen(w)).collect();
            return shape.stroke_styled(
                points,
                false,
                4.0,
                StrokeStyle::new().with_cap(LineCap::Round).with_dash_array([0.1, 7.0]),
                p.accent,
            );
        }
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
