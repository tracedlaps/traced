//! A track drawn on a canvas, in the theme's colours: outline, sectors, gates and travel arrows.
//! Its lines are worked out once per track; stroke widths are in points whatever the zoom.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Weak},
};

use rune::{Curve, Cx, El, LineCap, Path, Shape, ShapeGradient, canvas, canvas_with, el};
use traced_core::track::{LiveStatus, Track};

use crate::{
    layout::{Layout, SvgPoint},
    prefs::MapView,
    recorder::Recorder,
    state::State,
    theme::Palette,
};

/// A track's lines, in its projected metres (see `layout::svg_point`).
pub struct Drawing {
    pub layout: Layout,
    pub outline: Path,
    pub sectors: Vec<Path>,
    pub arrows: Vec<Path>,
}

/// Stroke widths, and the opacity of the sectors not highlighted. A width of 0 draws nothing.
struct Strokes {
    outline: f32,
    sector: f32,
    faint: f32,
    gate: f32,
    boundary: f32,
    arrow: f32,
}

const THUMB: Strokes = Strokes { outline: 3.0, sector: 3.0, faint: 0.9, gate: 0.0, boundary: 0.0, arrow: 0.0 };
const WHOLE: Strokes = Strokes { outline: 6.0, sector: 6.0, faint: 0.35, gate: 2.0, boundary: 3.0, arrow: 2.0 };
const FOLLOW: Strokes = Strokes { outline: 18.0, sector: 10.0, faint: 0.35, gate: 3.0, boundary: 5.0, arrow: 2.0 };
const CURRENT: f32 = 0.9;

/// From a track's metres to the points of the canvas it's drawn on.
#[derive(Clone, Copy)]
pub struct Fit {
    pub scale: f32,
    origin: [f32; 2],
}

impl Fit {
    /// All of `view_box`, centred.
    fn whole([x, y, w, h]: [f64; 4], [width, height]: [f32; 2]) -> Self {
        let scale = (width / w as f32).min(height / h as f32);
        Self { scale, origin: [width / 2.0 - (x + w / 2.0) as f32 * scale, height / 2.0 - (y + h / 2.0) as f32 * scale] }
    }

    pub fn at(&self, (x, y): SvgPoint) -> [f32; 2] {
        [self.origin[0] + x as f32 * self.scale, self.origin[1] + y as f32 * self.scale]
    }
}

impl Drawing {
    /// `track`'s, kept for as long as the track is.
    pub fn of(track: &Arc<Track>) -> Rc<Self> {
        thread_local!(static CACHE: RefCell<Vec<(Weak<Track>, Rc<Drawing>)>> = const { RefCell::new(Vec::new()) });
        CACHE.with_borrow_mut(|cache| {
            if let Some((_, d)) = cache.iter().find(|(t, _)| t.as_ptr() == Arc::as_ptr(track)) {
                return d.clone();
            }
            cache.retain(|(t, _)| t.strong_count() > 0);
            let d = Rc::new(Self::new(track));
            cache.push((Arc::downgrade(track), d.clone()));
            d
        })
    }

    fn new(track: &Track) -> Self {
        let layout = Layout::new(track);
        // `Layout` keeps its paths to itself, but writes them out.
        let markup = layout.markup(None, None);
        let paths = |class: &str| {
            let class = format!(r#"<path class="{class}""#);
            let tags = markup.split_inclusive("/>").filter(move |tag| tag.starts_with(&class));
            tags.filter_map(|tag| Some(Path::from_svg(tag.split_once(r#" d=""#)?.1.split_once('"')?.0))).collect::<Vec<_>>()
        };
        Self { outline: paths("outline").remove(0), sectors: paths("sector"), arrows: paths("arrow"), layout }
    }

    /// Gates are `gate_half` metres either side, or their real size.
    fn draw(&self, p: &Palette, s: &Strokes, fit: Fit, current: Option<usize>, gate_half: Option<f64>) -> Shape {
        let line = |shape: Shape, path: &Path, width, cap, color| {
            path.subpaths.iter().fold(shape, |shape, sub| {
                let points: Vec<_> = sub.points.iter().map(|&[x, y]| fit.at((x.into(), y.into()))).collect();
                shape.stroke_with(points, sub.closed, width, cap, color)
            })
        };
        let mut shape = line(Shape::new(), &self.outline, s.outline, LineCap::Round, p.line);
        for (k, sector) in self.sectors.iter().enumerate() {
            let color = p.sectors[k % 4].alpha(if current == Some(k) { CURRENT } else { s.faint });
            shape = line(shape, sector, s.sector, LineCap::Butt, color);
        }
        for &((x, y), (dx, dy), boundary) in &self.layout.gates {
            let k = gate_half.map_or(1.0, |half| half / dx.hypot(dy));
            let (a, b) = (fit.at((x - dx * k, y - dy * k)), fit.at((x + dx * k, y + dy * k)));
            let (width, color) = if boundary { (s.boundary, p.fg) } else { (s.gate, p.muted) };
            shape = shape.segment(a, b, width, LineCap::Butt, color);
        }
        self.arrows.iter().fold(shape, |shape, arrow| line(shape, arrow, s.arrow, LineCap::Round, p.muted))
    }
}

/// `track` whole and centred, sector `current` highlighted; `over` draws on top, placing points with `Fit::at`.
/// As tall as its width asks for, unless sized.
pub fn track_view(p: &'static Palette, track: &Arc<Track>, current: Option<usize>, over: impl Fn(Shape, Fit) -> Shape + 'static) -> El {
    let d = Drawing::of(track);
    let view_box @ [_, _, w, h] = d.layout.view_box;
    canvas_with(move |size, _| {
        let fit = Fit::whole(view_box, size);
        over(d.draw(p, &WHOLE, fit, current, Some(d.layout.gate_half())), fit)
    })
    .aspect_ratio((w / h) as f32)
    .role("img")
    .label(track.name.clone())
}

/// `track` small, beside its name.
pub fn thumb(p: &'static Palette, track: &Arc<Track>) -> El {
    let d = Drawing::of(track);
    canvas_with(move |size, _| d.draw(p, &THUMB, Fit::whole(d.layout.view_box, size), None, None)).size(64.0, 48.0).a11y_hidden()
}

/// The track being timed, filling its place, with where the run is on it: whole, or following the position
/// at a scale from the width alone, so it holds while what's around grows and shrinks. It glides without a rebuild.
pub fn live_track(p: &'static Palette, cx: &mut Cx<State>, recorder: &Recorder, view: MapView) -> Option<El> {
    const KEY: &str = "live-track";
    let run = recorder.run.as_ref()?;
    let track = run.track.as_ref()?;
    let current = match run.session?.status {
        LiveStatus::InProgress { sector, .. } => Some(sector),
        _ => None,
    };
    // A replay's fixes come its speed times as often.
    let glide = Curve::linear((1.0 / run.clock.speed()) as f32);
    let d = Drawing::of(track);
    let ([x, y, w, h], start) = (d.layout.view_box, d.layout.gates[0].0);
    let dot = |r: f32| {
        let dot = el().size(2.0 * r, 2.0 * r).radius(r).fill(p.accent).border(2.0, p.bg).pin(Some(-r), Some(-r), None, None);
        run.fix.map(|_| dot)
    };
    let map = el().key(KEY).w_full().h_full().clip_rounded(0.0);
    Some(
        match view {
            MapView::Overview => {
                let fit = Fit::whole(d.layout.view_box, cx.layout_size(KEY).unwrap_or_default());
                let at = recorder.live.dot.fit(fit.scale, fit.origin, start).smooth_with(glide);
                let whole = track_view(p, track, current, |shape, _| shape).w_full().h_full();
                map.child(whole).children(dot(d.layout.dot_r as f32 * fit.scale).map(|dot| dot.live_offset(at)))
            }
            MapView::Follow => {
                let width = cx.layout_with(KEY, |r| r[2]).unwrap_or_default();
                let scale = width / d.layout.follow_window() as f32;
                let fit = Fit { scale, origin: [-x as f32 * scale, -y as f32 * scale] };
                // The track moves under a still dot in the middle, the way opposite the position's.
                let at = recorder.live.dot.fit(-scale, fit.origin.map(|o| -o), start).smooth_with(glide);
                let whole = canvas(d.draw(p, &FOLLOW, fit, current, None)).key("track").size(w as f32 * scale, h as f32 * scale);
                let middle = el().size(0.0, 0.0).child(whole.absolute(0.0, 0.0).live_offset(at)).children(dot(width / 40.0));
                let edge = canvas_with(|[w, h], _| {
                    let (centre, fade) = ([w / 2.0, h / 2.0], [(0.65, p.bg.alpha(0.0)), (1.0, p.bg)]);
                    Shape::new().rect_gradient([0.0, 0.0, w, h], ShapeGradient::radial(centre, centre, fade))
                });
                map.center().child(middle).child(edge.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)))
            }
        }
        .role("img")
        .label(track.name.clone()),
    )
}

#[cfg(test)]
mod tests {
    use traced_core::gps::GPSFix;

    use super::*;
    use crate::{scenes, test, units::Units};

    #[test]
    fn the_track_glides_under_the_dot_without_a_rebuild() {
        let mut rt = test::app();
        let live = scenes::all().iter().find(|(name, _)| *name == "live").unwrap().1;
        live(&mut rt.state);
        rt.frame(0.0);
        let track = |rt: &rune::Runtime<State>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("track")).unwrap().rect;
        let (from, commits) = (track(&rt), rt.stats.commits);
        let run = rt.state.recorder.run.as_mut().unwrap();
        let at = run.track.as_ref().unwrap().point_at(230.0);
        run.fix = Some(GPSFix { latitude: at.y(), longitude: at.x(), ..Default::default() });
        rt.state.recorder.show(Units::Metric);
        let moved: Vec<_> = [0.1, 0.6, 1.2, 1.3]
            .map(|t| {
                rt.frame(t);
                let to = track(&rt);
                (to[0] - from[0]).hypot(to[1] - from[1])
            })
            .into();
        // Still going after half a second, there after one: 30 m at 380 points to 200 m, less the bend.
        assert!(moved[1] > moved[0] && moved[2] > moved[1] && moved[2] == moved[3], "{moved:?}");
        assert!((50.0..57.0).contains(&moved[3]), "{moved:?}");
        assert_eq!(rt.stats.commits, commits);
    }

    #[test]
    fn a_track_is_worked_out_once() {
        let tracks = crate::storage::Storage::memory().tracks();
        let first = Drawing::of(&tracks[0]);
        assert_eq!((first.sectors.len(), first.arrows.is_empty()), (3, false));
        assert!(Rc::ptr_eq(&first, &Drawing::of(&tracks[0].clone())));
        assert!(!Rc::ptr_eq(&first, &Drawing::of(&tracks[1])));
    }
}
