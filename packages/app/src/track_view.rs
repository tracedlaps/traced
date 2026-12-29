//! A track drawn on a canvas, in the theme's colours: outline, sectors, gates and travel arrows.
//! Its lines are worked out once per track, no finer than they're seen: Rune works a translucent stroke out again
//! from every point, whenever it's painted. Stroke widths are in points whatever the zoom.

use std::sync::{Arc, Mutex, Weak};

use geo::{LineString, Simplify};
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
    /// The outline and sectors as `thumb` draws them.
    small: (Path, Vec<Path>),
    pub arrows: Vec<Path>,
}

/// `path` without the points that take it less than `within` metres elsewhere.
fn simplified(path: &Path, within: f64) -> Path {
    let mut path = path.clone();
    for sub in &mut path.subpaths {
        let line: LineString<f32> = sub.points.iter().map(|&[x, y]| (x, y)).collect();
        sub.points = line.simplify(within as f32).into_iter().map(|c| [c.x, c.y]).collect();
    }
    path
}

/// How large `thumb` is, and how far its lines may be off: under half a pixel on a phone.
const THUMB_SIZE: [f32; 2] = [64.0, 48.0];
const THUMB_OFF: f64 = 0.1;
/// How far (m) the others' may be off: a fifth of a point at the closest `MapView::Follow` gets.
const OFF: f64 = 0.1;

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

static KEPT: Mutex<Vec<(Weak<Track>, Arc<Drawing>)>> = Mutex::new(Vec::new());

impl Drawing {
    /// `track`'s, kept for as long as the track is.
    pub fn of(track: &Arc<Track>) -> Arc<Self> {
        Self::kept(track).unwrap_or_else(|| {
            // Not while holding them: the UI may want another.
            let d = Arc::new(Self::new(track));
            let mut kept = KEPT.lock().unwrap();
            kept.retain(|(t, _)| t.strong_count() > 0);
            kept.push((Arc::downgrade(track), d.clone()));
            d
        })
    }

    pub fn kept(track: &Arc<Track>) -> Option<Arc<Self>> {
        KEPT.lock().unwrap().iter().find(|(t, _)| t.as_ptr() == Arc::as_ptr(track)).map(|(_, d)| d.clone())
    }

    /// Works `tracks`' out, for the UI to find them done.
    pub fn prepare(tracks: &[Arc<Track>]) {
        tracks.iter().for_each(|t| _ = Self::of(t));
    }

    fn new(track: &Track) -> Self {
        let mut layout = Layout::new(track);
        // `Layout` keeps its paths to itself, but writes them out.
        let markup = layout.markup(None, None);
        let paths = |class: &str| {
            let class = format!(r#"<path class="{class}""#);
            let tags = markup.split_inclusive("/>").filter(move |tag| tag.starts_with(&class));
            tags.filter_map(|tag| Some(Path::from_svg(tag.split_once(r#" d=""#)?.1.split_once('"')?.0))).collect::<Vec<_>>()
        };
        let all = |paths: &[Path], within| paths.iter().map(|path| simplified(path, within)).collect::<Vec<_>>();
        let (outline, sectors) = (simplified(&paths("outline")[0], OFF), all(&paths("sector"), OFF));
        // `Layout` leaves room round the waypoints, but between them the curve goes further out.
        let points = outline.subpaths.iter().flat_map(|s| &s.points);
        let ends = points.fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |[a, b, c, d], &[x, y]| [a.min(x), b.min(y), c.max(x), d.max(y)]);
        let [x0, y0, x1, y1] = ends.map(f64::from);
        let pad = 0.05 * (x1 - x0).max(y1 - y0);
        layout.view_box = [x0 - pad, y0 - pad, x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad];
        let off = THUMB_OFF / f64::from(Fit::whole(layout.view_box, THUMB_SIZE).scale);
        Self { small: (simplified(&outline, off), all(&sectors, off)), outline, sectors, arrows: paths("arrow"), layout }
    }

    /// Gates are `gate_half` metres either side, or their real size.
    fn draw(
        &self,
        p: &Palette,
        s: &Strokes,
        (outline, sectors): (&Path, &[Path]),
        fit: Fit,
        current: Option<usize>,
        gate_half: Option<f64>,
    ) -> Shape {
        let line = |shape: Shape, path: &Path, width, cap, color| {
            path.subpaths.iter().fold(shape, |shape, sub| {
                let points: Vec<_> = sub.points.iter().map(|&[x, y]| fit.at((x.into(), y.into()))).collect();
                shape.stroke_with(points, sub.closed, width, cap, color)
            })
        };
        let mut shape = line(Shape::new(), outline, s.outline, LineCap::Round, p.line);
        for (k, sector) in sectors.iter().enumerate() {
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
        over(d.draw(p, &WHOLE, (&d.outline, &d.sectors), fit, current, Some(d.layout.gate_half())), fit)
    })
    .aspect_ratio((w / h) as f32)
    .role("img")
    .label(track.name.clone())
}

/// `track` small, beside its name. Kept as a picture: a swipe fades it, which would have it worked out each frame.
pub fn thumb(p: &'static Palette, track: &Arc<Track>) -> El {
    let d = Drawing::of(track);
    let [w, h] = THUMB_SIZE;
    canvas_with(move |size, _| d.draw(p, &THUMB, (&d.small.0, &d.small.1), Fit::whole(d.layout.view_box, size), None, None))
        .size(w, h)
        .cache()
        .a11y_hidden()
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
                let whole = canvas(d.draw(p, &FOLLOW, (&d.outline, &d.sectors), fit, current, None))
                    .key("track")
                    .size(w as f32 * scale, h as f32 * scale);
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
    use crate::{
        recorder::{Kind, Run},
        scenes,
        state::Route,
        test,
        units::Units,
    };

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
        assert!(Arc::ptr_eq(&first, &Drawing::of(&tracks[0].clone())));
        assert!(!Arc::ptr_eq(&first, &Drawing::of(&tracks[1])));
    }

    #[test]
    fn the_curve_between_waypoints_is_in_view() {
        let d = Drawing::of(&Arc::new(test::winding(5, 0).build().unwrap()));
        let [x, y, w, h] = d.layout.view_box;
        for &at in d.outline.subpaths.iter().flat_map(|s| &s.points) {
            let [px, py] = at.map(f64::from);
            let room = [px - x, x + w - px, py - y, y + h - py].into_iter().fold(f64::MAX, f64::min);
            assert!(room > 0.045 * w.max(h), "{room} m at {at:?}");
        }
    }

    /// However many points it has: strokes are worked out from every one.
    #[test]
    fn a_long_track_draws_no_more_than_is_seen() {
        let long = Arc::new(test::winding(5000, 0).build().unwrap());
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        rt.frame(0.0);
        let drawn = |rt: &mut rune::Runtime<State>| {
            rt.invalidate();
            rt.frame(0.016);
            rt.frame(0.016);
            rt.instances.len()
        };
        let without = drawn(&mut rt);
        rt.state.saved_tracks.push(long.clone());
        let thumb = drawn(&mut rt) - without;
        assert!((50..600).contains(&thumb), "{thumb}");
        rt.state.recorder.run = Some(Run::still(Kind::Recording, Some(long)));
        rt.state.show(Route::Live);
        for view in [MapView::Overview, MapView::Follow] {
            rt.state.live_map = view;
            let live = drawn(&mut rt);
            assert!((500..5000).contains(&live), "{live}");
        }
    }
}
