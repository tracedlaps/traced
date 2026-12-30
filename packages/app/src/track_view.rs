//! A track drawn on a canvas: the road, its sectors and gates.
//! Its lines are worked out once per track, no finer than they're seen: Rune works a translucent stroke out again
//! from every point, whenever it's painted. Stroke widths are in points whatever the zoom.

use std::sync::{Arc, Mutex, Weak};

use geo::{LineString, Simplify};
use rune::{Color, Curve, El, LineCap, Path, Shape, canvas, canvas_with, el};
use traced_core::track::{LiveSessionSnapshot, LiveStatus, Track};

use crate::{
    layout::{Layout, SvgPoint},
    recorder::Recorder,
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
const THUMB_SIZE: [f32; 2] = [72.0, 56.0];
const THUMB_OFF: f64 = 0.1;
/// How far (m) the others' may be off: under a fifth of a point as large as they're drawn.
const OFF: f64 = 0.1;

/// Stroke widths. A width of 0 draws nothing.
struct Strokes {
    outline: f32,
    sector: f32,
    gate: f32,
    boundary: f32,
}

const THUMB: Strokes = Strokes { outline: 0.0, sector: 3.5, gate: 0.0, boundary: 0.0 };
const WHOLE: Strokes = Strokes { outline: 13.0, sector: 5.5, gate: 2.0, boundary: 3.5 };
/// A replay's.
const RUN: Strokes = Strokes { outline: 15.0, sector: 7.0, gate: 2.5, boundary: 4.0 };

/// Each sector's colour: how it went once driven, plain while driven, faint before; plain too with no lap running.
fn paces(p: &Palette, session: Option<&LiveSessionSnapshot>) -> Vec<Color> {
    let Some((session, current)) = session.and_then(|s| match s.status {
        LiveStatus::Armed => None,
        LiveStatus::InProgress { sector, .. } => Some((s, sector)),
        LiveStatus::Finished => Some((s, s.sectors.len())),
    }) else {
        return Vec::new();
    };
    let paces = session.sectors.iter().enumerate().map(|(k, s)| match s.and_then(|s| s.pace).filter(|_| k != current) {
        Some(pace) => p.pace(pace),
        None if k <= current => p.track,
        None => p.muted,
    });
    paces.collect()
}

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
        colors: &[Color],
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
            shape = line(shape, sector, s.sector, LineCap::Round, colors.get(k).copied().unwrap_or(p.track));
        }
        for &((x, y), (dx, dy), boundary) in self.layout.gates.iter().filter(|_| s.gate > 0.0) {
            let k = gate_half.map_or(1.0, |half| half / dx.hypot(dy));
            let (a, b) = (fit.at((x - dx * k, y - dy * k)), fit.at((x + dx * k, y + dy * k)));
            shape = shape.segment(a, b, if boundary { s.boundary } else { s.gate }, LineCap::Butt, p.fg);
        }
        shape
    }
}

/// `track` whole and centred, sector `k` in `colors[k]` if given; `over` draws on top, placing points with `Fit::at`.
/// As tall as its width asks for, unless sized.
pub fn track_view(p: &'static Palette, track: &Arc<Track>, colors: Vec<Color>, over: impl Fn(Shape, Fit) -> Shape + 'static) -> El {
    let d = Drawing::of(track);
    let view_box @ [_, _, w, h] = d.layout.view_box;
    canvas_with(move |size, _| {
        let fit = Fit::whole(view_box, size);
        over(d.draw(p, &WHOLE, (&d.outline, &d.sectors), fit, &colors, Some(d.layout.gate_half())), fit)
    })
    .aspect_ratio((w / h) as f32)
    .role("img")
    .label(track.name.clone())
}

/// `track` small, beside its name. Kept as a picture: a swipe fades it, which would have it worked out each frame.
pub fn thumb(p: &'static Palette, track: &Arc<Track>) -> El {
    let d = Drawing::of(track);
    let [w, h] = THUMB_SIZE;
    canvas_with(move |size, _| d.draw(p, &THUMB, (&d.small.0, &d.small.1), Fit::whole(d.layout.view_box, size), &[], None))
        .size(w, h)
        .cache()
        .a11y_hidden()
}

/// The whole track being timed, `width` wide and no taller than `max_h`, with an arrow where the run is, pointing where
/// it's going. It glides without a rebuild.
pub fn run_map(p: &'static Palette, recorder: &Recorder, width: f32, max_h: f32) -> Option<El> {
    let run = recorder.run.as_ref()?;
    let track = run.track.as_ref()?;
    let d = Drawing::of(track);
    let view_box @ [_, _, w, h] = d.layout.view_box;
    let size @ [width, height] = [width, (width * (h / w) as f32).min(max_h)];
    let fit = Fit::whole(view_box, size);
    let whole = canvas(d.draw(p, &RUN, (&d.outline, &d.sectors), fit, &paces(p, run.session.as_ref()), Some(d.layout.gate_half())))
        .size(width, height);
    // A replay's fixes come its speed times as often.
    let glide = |secs: f64| Curve::linear((secs / run.clock.speed()) as f32);
    let arrow = run.fix.map(|_| {
        let dot = &recorder.live.dot;
        let at = dot.fit(fit.scale, fit.origin, d.layout.gates[0].0).smooth_with(glide(1.0));
        let shape = Path::from_svg("M20 1L34.8 35.6L20 28L5.2 35.6Z");
        let shape = Shape::new().stroke_path(&shape, 6.0, LineCap::Round, p.bg).fill_path(&shape, p.accent);
        canvas(shape)
            .key("arrow")
            .size(40.0, 40.0)
            .absolute(-20.0, -20.0)
            .live_offset(at)
            .live_rotation(dot.heading.smooth_with(glide(0.3)))
    });
    Some(el().size(width, height).shrink_by(0.0).child(whole).children(arrow).role("img").label(track.name.clone()))
}

#[cfg(test)]
mod tests {
    use traced_core::gps::GPSFix;

    use super::*;
    use crate::{
        recorder::{Kind, Run},
        scenes,
        state::{Route, State},
        test,
        units::Units,
    };

    #[test]
    fn the_arrow_glides_and_turns_without_a_rebuild() {
        let mut rt = test::app();
        let replay = scenes::all().iter().find(|(name, _)| *name == "live-replay").unwrap().1;
        replay(&mut rt.state);
        rt.frame(0.0);
        let middle = |rt: &rune::Runtime<State>| {
            let [x, y, w, h] = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("arrow")).unwrap().rect;
            [x + w / 2.0, y + h / 2.0]
        };
        let (from, commits, heading) = (middle(&rt), rt.stats.commits, rt.state.recorder.live.dot.heading.get());
        let run = rt.state.recorder.run.as_mut().unwrap();
        let at = run.track.as_ref().unwrap().point_at(530.0);
        run.fix = Some(GPSFix { latitude: at.y(), longitude: at.x(), ..Default::default() });
        rt.state.recorder.show(Units::Metric);
        // At 2×, there after half a second.
        let moved = [0.05, 0.3, 0.6, 0.7].map(|t| {
            rt.frame(t);
            let to = middle(&rt);
            (to[0] - from[0]).hypot(to[1] - from[1])
        });
        assert!(moved[1] > moved[0] && moved[2] > moved[1] && (moved[2] - moved[3]).abs() < 0.01, "{moved:?}");
        assert_ne!(rt.state.recorder.live.dot.heading.get(), heading);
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
        rt.state.recorder.run = Some(Run::still(Kind::Replay(Default::default(), Arc::default()), Some(long)));
        rt.state.recorder.run.as_mut().unwrap().session = Some(Default::default());
        rt.state.show(Route::Live);
        let replay = drawn(&mut rt);
        assert!((500..5000).contains(&replay), "{replay}");
    }
}
