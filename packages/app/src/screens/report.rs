//! What a session came to, live or saved: its best lap, all of them, and its figures; `laps` shows more of each.
//! The fixes are read and the braking found once, off the UI thread; the rest shows meanwhile.

use std::{f64::consts::TAU, rc::Rc, sync::Arc};

use chrono::{DateTime, TimeDelta, Utc};
use rune::{El, GridTrack, LineCap, Path, Tx, canvas_with_live, col, el, row, text};
use tokio::task::spawn_blocking;
use traced_core::{
    braking::{BrakingZone, braking_zones},
    gps::GPSFix,
    imu::{GForces, GPeaks},
    recorder::RecordingSummary,
    speedometer::SpeedometerSnapshot,
    timing::{Pace, along_lap, best_lap, paces, previous_best},
    track::{Boundary, Completed, Lap, Session, Track, TrackShape, Waypoint},
};
use uuid::Uuid;

use super::{lap_chart::Reading, laps};
use crate::{
    bg,
    layout::{SvgPoint, svg_point},
    recorder::waypoint,
    scenes::Scene,
    state::{Route, State},
    storage::Storage,
    theme::{self, Palette, SMALL_GAP},
    track_view::{Drawing, track_view},
    units::{Units, delta, lap_time, sector_time},
    widgets::{self, icon, icons},
};

#[derive(Default)]
pub struct Ui {
    /// The lap tapped.
    pub chosen: Option<usize>,
    /// The reply awaited: one for a screen since left matches nothing.
    pub wanted: Option<Arc<()>>,
    pub data: Option<Arc<Data>>,
}

/// Where a session's fixes are.
#[derive(Clone)]
pub enum Fixes {
    Stopped(Arc<RecordingSummary>),
    Saved(Uuid),
}

/// What's worked out from a session's fixes.
pub struct Data {
    /// Each lap; none without a track.
    pub laps: Vec<Driven>,
    /// The track's best lap.
    pub pb: Driven,
    /// Where it went, without a track: for the map.
    pub path: Vec<Waypoint>,
}

/// A lap as driven: (metres past the start gate, value) per fix, and where it braked.
#[derive(Default)]
pub struct Driven {
    pub speed: Arc<[(f64, f32)]>,
    pub elevation: Arc<[(f64, f32)]>,
    pub zones: Vec<BrakingZone>,
}

impl Driven {
    fn new(lap: &[(f64, GPSFix)]) -> Self {
        Self {
            speed: lap.iter().map(|(d, f)| (*d, f.speed_ms)).collect(),
            elevation: lap.iter().filter_map(|(d, f)| Some((*d, f.altitude_m?))).collect(),
            zones: braking_zones(lap),
        }
    }
}

impl Data {
    fn new(storage: &Storage, track: Option<&Arc<Track>>, session: Option<&Session>, fixes: &Fixes) -> Self {
        let read;
        let fixes = match fixes {
            Fixes::Stopped(summary) => &summary.fixes,
            Fixes::Saved(id) => {
                read = storage.fixes(*id);
                &read
            }
        };
        let timed = track.zip(session.map(Session::laps).filter(|laps| !laps.is_empty()));
        Self {
            laps: timed.map_or_else(Vec::new, |(t, laps)| laps.iter().map(|lap| Driven::new(&along_lap(t, lap, fixes))).collect()),
            pb: timed.map_or_else(Default::default, |(t, _)| Driven::new(&storage.best_lap_along(t))),
            path: match session {
                Some(_) => Vec::new(),
                None => fixes.iter().copied().map(waypoint).collect(),
            },
        }
    }
}

pub fn track_of<'a>(tracks: &'a [Arc<Track>], session: Option<&Session>) -> Option<&'a Arc<Track>> {
    session.and_then(|x| tracks.iter().find(|t| t.uuid == x.track_id))
}

/// Shows what's been worked out: the numbers in the report, the path on a saved recording's map.
fn arrived(s: &mut State, data: Data) {
    s.saved_results.map.trace(data.path.iter().copied());
    s.report.data = Some(Arc::new(data));
}

fn load(s: &mut State, fixes: Fixes, session: Option<Session>) {
    let wanted = Arc::new(());
    s.report.wanted = Some(wanted.clone());
    let (storage, track) = (s.storage.clone(), track_of(&s.saved_tracks, session.as_ref()).cloned());
    let work = move || Data::new(&storage, track.as_ref(), session.as_ref(), &fixes);
    bg::run(async move { spawn_blocking(work).await }, move |s, data| {
        if let Ok(data) = data
            && s.report.wanted.as_ref().is_some_and(|w| Arc::ptr_eq(w, &wanted))
        {
            arrived(s, data);
        }
    });
}

/// Loads what's worked out once shown.
pub fn loading(el: El, fixes: Fixes, session: Option<&Session>) -> El {
    let session = session.cloned();
    el.on_mount(move |s: &mut State, tx: &mut Tx| {
        tx.live_only();
        load(s, fixes.clone(), session.clone());
    })
}

/// The size of the best lap's time.
pub fn best_size(wide: bool) -> f32 {
    if wide { 76.0 } else { 104.0 }
}

/// The clean lap to show first: the fastest.
pub fn fastest(laps: &[Lap]) -> Option<usize> {
    (0..laps.len()).filter(|&i| !laps[i].gps_gap).min_by_key(|&i| laps[i].duration())
}

/// The best lap (or that there's none), its time `size` tall, all of them, and the session's figures.
pub fn view(
    s: &State,
    p: &'static Palette,
    fixes: Fixes,
    speed: SpeedometerSnapshot,
    session: Option<&Session>,
    g: Option<&GForces>,
    size: f32,
) -> [Option<El>; 3] {
    let units = s.units;
    let laps = session.map_or(&[][..], Session::laps);
    let (of, new) = match &fixes {
        Fixes::Stopped(summary) => (format!("{:p}", Arc::as_ptr(summary)), true),
        Fixes::Saved(id) => (id.to_string(), false),
    };
    let mut figures = vec![
        (t!("stat-top"), units.speed(speed.top_speed_ms)),
        (t!("stat-avg"), units.speed(speed.average_speed_ms)),
        (t!("stat-distance"), units.distance(speed.distance_m)),
        (t!("stat-time"), lap_time(speed.elapsed.as_secs_f64())),
    ];
    if let Some(GForces { peaks, .. }) = g {
        let peaks = [
            (t!("short-braking"), peaks.braking),
            (t!("short-accelerating"), peaks.accelerating),
            (t!("short-left"), peaks.left),
            (t!("short-right"), peaks.right),
        ];
        figures.extend(peaks.map(|(name, g)| (name, format!("{g:.2} g"))));
    }
    let figures = widgets::figures(p, 4, 18.0, figures.into_iter().map(|(name, value)| (name, text(value).wrap())));
    let to = match fixes {
        Fixes::Stopped(_) => None,
        Fixes::Saved(id) => Some(id),
    };
    let figures = loading(figures.key(format!("figures-{of}-{:?}", session.map(|x| x.track_id))), fixes, session);
    let none = (session.is_some() && laps.is_empty()).then(|| widgets::body(p, t!("no-completed-laps")));
    let best = none.or_else(|| hero(s, p, session?, new, size));
    [best, session.filter(|_| !laps.is_empty()).map(|x| lap_table(s, p, x, to)), Some(figures)]
}

/// The best lap of `session`, against the track's best, or the one before if it is that.
fn hero(s: &State, p: &Palette, session: &Session, new: bool, size: f32) -> Option<El> {
    let laps = session.laps();
    let i = fastest(laps)?;
    let lap = &laps[i];
    let best = best_lap(&s.recordings, session.track_id).map(|(_, lap)| lap);
    let is_best = best == Some(lap);
    let other = if is_best { previous_best(&s.recordings, session.track_id, laps) } else { best };
    let title = if matches!(session.completed, Completed::Run(_)) { t!("run") } else { t!("best-lap-n", n: i + 1) };
    let award = is_best.then(|| widgets::award(p, if new { t!("new-personal-best") } else { t!("personal-best-short") }));
    let title = row()
        .flex_wrap()
        .justify_between()
        .items_center()
        .gap(SMALL_GAP)
        .min_h(24.0)
        .child(text(title).font(theme::label()).color(p.muted).wrap().shrink())
        .children(award);
    let time = theme::number_to(size, 700.0, 112.0).tracking(-0.02 * size).lh(0.846 * size);
    let time = text(lap_time(lap.duration().as_seconds_f64())).font(time).color(p.fg);
    let against = other.map(|other| {
        let on = widgets::small(p, t!("on-time", time: lap_time(other.duration().as_seconds_f64())));
        col().items_end().child(gap(p, lap, other).font(theme::number_to(30.0, 700.0, 36.0))).child(on)
    });
    let time = row().flex_wrap().justify_between().items_end().gaps(4.0, SMALL_GAP).child(time).children(against);
    Some(col().gap(6.0).child(title).child(time))
}

/// How much slower or faster than `other`, in the pace colours.
pub fn gap(p: &Palette, lap: &Lap, other: &Lap) -> El {
    let d = lap.delta(other);
    text(delta(d)).color(p.gap(d))
}

fn digits(p: &Palette, s: impl Into<String>) -> El {
    text(s.into()).font(theme::number(17.0, 600.0)).color(p.fg)
}

/// What tapping a row by its index does.
type Pick = Rc<dyn Fn(&mut State, usize)>;

/// Columns as wide as their cells need, those from `right` on set to the right; too wide, it scrolls sideways.
/// With `on`, a tap picks a row; `lit`'s is filled.
fn table(p: &Palette, head: Vec<String>, right: usize, rows: impl Iterator<Item = Vec<El>>, lit: Option<usize>, on: Option<Pick>) -> El {
    let n = head.len();
    let head = head.into_iter().map(|h| text(h).font(theme::text_style(13.0, 400.0)).color(p.muted)).collect();
    let mut grid = col().w_fit().min_w_frac(1.0).grid_columns(&vec![GridTrack::auto(); n]);
    for (r, cells) in std::iter::once(head).chain(rows).enumerate() {
        let i = r.checked_sub(1);
        let back = col().justify_end().grid_place(0, n, r, 1).child(widgets::rule(p));
        grid = grid.child(if i.is_some() && i == lit { back.fill(p.card) } else { back });
        grid = grid.children(cells.into_iter().enumerate().map(|(c, cell)| {
            let place = row().items_center().px(4.0).min_h(if i.is_some() { 46.0 } else { 32.0 }).grid_place(c, 1, r, 1);
            if c >= right { place.justify_end() } else { place }.child(cell)
        }));
        // Over the cells, so a press anywhere on the row is its own.
        if let Some((i, on)) = i.zip(on.clone()) {
            let hit = el().grid_place(0, n, r, 1).role("button").label(t!("lap-n", n: i + 1));
            grid = grid.child(hit.on_press(move |s: &mut State| on(s, i)));
        }
    }
    col().scroll_x().scroll_edge_fade(24.0).child(grid)
}

/// Each lap and its sectors, in their pace colours; a tap shows more of it.
fn lap_table(s: &State, p: &Palette, session: &Session, to: Option<Uuid>) -> El {
    let laps = session.laps();
    let best = best_lap(&s.recordings, session.track_id).map(|(_, lap)| lap);
    let paces = paces(&s.recordings, session.track_id, laps);
    // One sector is the lap.
    let sectors = laps.iter().map(|lap| lap.splits().count()).max().filter(|&n| n > 1).unwrap_or(0);
    let head = ["#".into(), t!("stat-time"), t!("braking-vs-pb")].into_iter().chain((1..=sectors).map(|k| format!("S{k}")));
    let rows = laps.iter().zip(&paces).enumerate().map(|(i, (lap, paces))| {
        let gps = lap.gps_gap.then(|| el().role("img").label(t!("gps-gap")).child(icon(icons::WARNING, 14.0, p.accent_ink)));
        let time = row().gap(4.0).items_center().child(digits(p, lap_time(lap.duration().as_seconds_f64()))).children(gps);
        let pb = match best {
            Some(b) if b == lap => digits(p, t!("pb")).color(p.accent_ink),
            Some(b) => gap(p, lap, b).font(theme::number(17.0, 600.0)),
            None => el(),
        };
        let splits = lap.splits().enumerate().take(sectors).map(|(k, time)| {
            let pace = paces.get(k).copied().flatten();
            digits(p, sector_time(time.as_seconds_f64())).color(pace.map_or(p.fg, |pace| p.pace(pace)))
        });
        let mut cells = vec![digits(p, (i + 1).to_string()).color(p.muted), time, pb];
        cells.extend(splits);
        cells.resize_with(3 + sectors, el);
        cells.push(icon(icons::FORWARD, 14.0, p.muted));
        cells
    });
    let open = Rc::new(move |s: &mut State, i| laps::open(s, to, i));
    let table = table(p, head.chain([String::new()]).collect(), 3, rows, fastest(laps), Some(open));
    let key = |pace, name| {
        let square = el().size(10.0, 10.0).radius(2.0).fill(p.pace(pace));
        row().gap(6.0).items_center().child(square).child(text(name).font(theme::text_style(13.0, 400.0)).color(p.muted))
    };
    let legend = (sectors > 0 && paces.iter().flatten().any(Option::is_some)).then(|| {
        row()
            .flex_wrap()
            .gaps(4.0, 14.0)
            .child(key(Pace::Fastest, t!("overall-best")))
            .child(key(Pace::Ahead, t!("personal-best-short")))
            .child(key(Pace::Behind, t!("slower")))
    });
    col().gap(12.0).child(table).children(legend)
}

pub fn braking_table(p: &Palette, units: Units, zones: &[BrakingZone], pb: &[BrakingZone]) -> El {
    let compare = !pb.is_empty();
    let head = ["#".into(), t!("braking-at"), t!("braking-speeds"), t!("braking-peak")]
        .into_iter()
        .chain(compare.then(|| t!("braking-vs-pb")))
        .collect();
    let rows = zones.iter().enumerate().map(|(n, z)| {
        let speeds = format!("{} → {}", units.speed_value(z.entry_ms), units.speed(z.exit_ms));
        let mut cells = vec![
            digits(p, (n + 1).to_string()).color(p.muted),
            digits(p, units.length(z.at_m)),
            digits(p, speeds),
            digits(p, format!("{:.2} g", z.peak_g)),
        ];
        // Braking later than the PB is ahead.
        cells.extend(compare.then(|| {
            z.counterpart(pb).map_or_else(el, |other| {
                let later = z.at_m - other.at_m;
                let sign = if later < 0.0 { "−" } else { "+" };
                let color = if later.abs() < 1.0 {
                    p.fg
                } else if later > 0.0 {
                    p.ahead
                } else {
                    p.behind
                };
                digits(p, format!("{sign}{}", units.length(later.abs()))).color(color)
            })
        }));
        cells
    });
    table(p, head, 4, rows, None, None)
}

/// The track with each braking zone where it was driven, numbered at its braking point, and the PB's braking points as rings;
/// an arrow where the chart is `touched`. No larger than `most`.
pub fn braking_map(
    p: &'static Palette,
    most: [f32; 2],
    track: &Arc<Track>,
    zones: &[BrakingZone],
    pb: &[BrakingZone],
    touched: &Reading,
) -> El {
    let drawing = Drawing::of(track);
    let layout = &drawing.layout;
    let [x, y, w, h] = layout.view_box;
    // Whole: sized here, so the numbers can be placed on it.
    let width = most[0].min((w / h) as f32 * most[1]);
    let scale = width / w as f32;
    let points = |z: &BrakingZone| z.path.iter().map(|&w| svg_point(track, w)).collect::<Vec<SvgPoint>>();
    let paths: Vec<_> = zones.iter().map(points).collect();
    let rings: Vec<_> = pb.iter().filter_map(|z| points(z).first().copied()).collect();
    let r = layout.dot_r;
    let radius = 1.4 * r as f32 * scale;
    let numbers: Vec<_> = paths
        .iter()
        .filter_map(|path| path.first())
        .zip(1..)
        .map(|(&(px, py), n): (_, usize)| {
            let digits = text(n.to_string()).font(theme::text_style(1.3 * radius, 700.0)).color(p.on_stop);
            let at = [(px - x) as f32 * scale - radius, (py - y) as f32 * scale - radius];
            el().size(2.0 * radius, 2.0 * radius).radius(radius).center().fill(p.stop).absolute(at[0], at[1]).child(digits)
        })
        .collect();
    let faint = vec![p.muted.alpha(0.6); drawing.sectors.len()];
    let drawn = track_view(p, track, faint, move |mut shape, fit| {
        for path in &paths {
            shape = shape.stroke(path.iter().map(|&at| fit.at(at)).collect::<Vec<_>>(), 6.0, p.stop);
        }
        rings.iter().fold(shape, |shape, &ring| {
            let circle = Path::arc(fit.at(ring), r as f32 * fit.scale, 0.0, TAU as f32);
            shape.fill_path(&circle, p.bg).stroke_path(&circle, 2.0, LineCap::Butt, p.fg)
        })
    });
    let (at, on, first) = (touched.at.clone(), track.clone(), track.gates_ordered().next().map_or(0.0, |g| g.distance_along_track));
    let arrow = canvas_with_live(&touched.rev, move |_, _, shape| {
        let Some(d) = at.get() else { return shape };
        let place = |d: f64| {
            let d = if matches!(on.boundary, Boundary::Closed { .. }) { d.rem_euclid(on.length()) } else { d };
            let (px, py) = svg_point(&on, on.point_at(d));
            [(px - x) as f32 * scale, (py - y) as f32 * scale]
        };
        let ([x, y], [bx, by], [ax, ay]) = (place(first + d), place(first + d - 2.0), place(first + d + 2.0));
        let (sin, cos) = (ay - by).atan2(ax - bx).sin_cos();
        let corner = |[along, aside]: [f32; 2]| [x + along * cos - aside * sin, y + along * sin + aside * cos];
        let arrow = Path::new().polygon([[14.0, 0.0], [-10.0, 10.0], [-5.0, 0.0], [-10.0, -10.0]].map(corner));
        shape.stroke_path(&arrow, 5.0, LineCap::Round, p.bg).fill_path(&arrow, p.accent)
    });
    let arrow = arrow.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert();
    el().size(width, width * (h / w) as f32).self_center().child(drawn.w_full().h_full()).children(numbers).child(arrow)
}

// Made-up sessions, for scenes and tests.

/// A fix a second round `track` from `start`, a lap (or the run) at each of `paces`, easing off every 280 m.
pub fn drive(track: &Track, start: DateTime<Utc>, paces: &[f64]) -> Vec<GPSFix> {
    let gates: Vec<_> = track.gates_ordered().collect();
    let (first, last) = (gates[0], gates[gates.len() - 1]);
    let closed = matches!(track.boundary, Boundary::Closed { .. });
    let lap = if closed { track.lap_length() } else { last.distance_along_track - first.distance_along_track };
    let (mut past, mut fixes) = (-30.0, Vec::new());
    while past < paces.len() as f64 * lap + 30.0 {
        let n = ((past / lap).max(0.0) as usize).min(paces.len() - 1);
        let speed = 22.0 * paces[n] * (0.75 + 0.25 * (past / 280.0 * TAU + 0.4 * n as f64).cos());
        let d = first.distance_along_track + past;
        // Straight on past an open track's ends, so its gates are crossed.
        let beyond = [(past < 0.0).then_some(first), (past > lap).then_some(last)].into_iter().flatten().next();
        let at = match beyond.filter(|_| !closed) {
            Some(g) => track.projection.unproject((g.center.0 + g.direction * (d - g.distance_along_track)).into()),
            None => track.point_at(d.rem_euclid(if closed { lap } else { f64::MAX })),
        };
        fixes.push(GPSFix {
            latitude: at.y(),
            longitude: at.x(),
            speed_ms: speed as f32,
            altitude_m: Some((300.0 + 8.0 * (past / lap * TAU).sin()) as _),
            timestamp: start + TimeDelta::seconds(fixes.len() as i64),
            ..Default::default()
        });
        past += speed;
    }
    fixes
}

/// Stores `fixes` as a finished recording, with g-forces.
pub fn record(storage: &Storage, track: Option<&Arc<Track>>, fixes: Vec<GPSFix>) -> (Uuid, RecordingSummary) {
    let start = fixes[0].timestamp;
    let (id, mut journal) = storage.begin(start, track.map(|t| &**t)).expect("a store");
    fixes.iter().for_each(|&f| journal.on_fix(f));
    let mut summary = RecordingSummary::replay(start, fixes, Vec::new(), track.cloned());
    let peaks = GPeaks { braking: 0.35, accelerating: 0.16, left: 0.43, right: 0.47 };
    let laps = summary.session.as_ref().map_or(0, |s| s.laps().len());
    summary.g = Some(GForces { peaks, laps: vec![peaks; laps], alignment: None });
    storage.finish(id, &summary);
    (id, summary)
}

/// A fixed instant `days` into the made-up sessions.
pub fn day(days: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(1_790_000_000, 0).expect("a date") + TimeDelta::days(days)
}

/// Two sessions on the first preset, the later one faster: the older's id, and the later's summary.
pub fn sessions(s: &mut State) -> (Uuid, Arc<RecordingSummary>) {
    let track = s.saved_tracks[0].clone();
    let (older, _) = record(&s.storage, Some(&track), drive(&track, day(0), &[0.9, 0.93]));
    let (_, newer) = record(&s.storage, Some(&track), drive(&track, day(3), &[0.95, 1.02, 0.97]));
    s.recordings = s.storage.recordings();
    (older, Arc::new(newer))
}

/// A screen showing a session, its data already worked out: scenes aren't waited on.
pub fn show(s: &mut State, route: Route) {
    s.recordings = s.storage.recordings();
    s.show(route);
    let (session, fixes) = match (route, &s.recorder.last_summary) {
        (Route::SavedResults(id) | Route::Laps(Some(id)), _) => {
            (s.recordings.iter().find(|r| r.id == id).and_then(|r| r.session.clone()), Fixes::Saved(id))
        }
        (_, Some(summary)) => (summary.session.clone(), Fixes::Stopped(summary.clone())),
        _ => return,
    };
    let data = Data::new(&s.storage, track_of(&s.saved_tracks, session.as_ref()), session.as_ref(), &fixes);
    arrived(s, data);
}

pub const SCENES: &[Scene] = &[("report-six-sectors", |s| {
    let preset = s.saved_tracks[0].clone();
    let at = |k: f64| preset.point_at(preset.lap_length() * k / 6.0);
    let track = Track::builder("Six sectors", TrackShape::Closed { gate: at(0.0) }).waypoints(preset.waypoints.iter().copied());
    let track = (1..6).fold(track, |t, k| t.sector_gate_at(at(k as f64)));
    s.storage.put_track(&track);
    s.saved_tracks = s.storage.tracks();
    let track = s.saved_tracks.last().expect("just put").clone();
    let mut fixes = drive(&track, day(0), &[0.9, 1.0, 0.95]);
    // A dropout in the last lap.
    fixes.drain(fixes.len() - 20..fixes.len() - 12);
    let (id, _) = record(&s.storage, Some(&track), fixes);
    show(s, Route::SavedResults(id));
})];

#[cfg(test)]
pub mod tests {
    use std::{thread, time::Duration};

    use rune::Runtime;

    use super::*;
    use crate::{
        prefs::Language,
        screens::{lap_chart, results, saved_results},
        test::{self, drag, says},
    };

    /// The older of two sessions, opened from History in a window `height` tall.
    pub fn opened(height: f32) -> (Runtime<State>, Uuid) {
        let mut rt = test::app_at((412.0, height), true);
        let (older, _) = sessions(&mut rt.state);
        rt.state.show(Route::History);
        rt.state.push(Route::SavedResults(older));
        (rt, older)
    }

    #[test]
    fn braking_is_worked_out_off_the_ui_thread() {
        let (mut rt, _) = opened(915.0);
        rt.frame(0.0);
        assert!(rt.state.report.data.is_none() && says(&rt, "S3") && says(&rt, "Best lap · lap 2"));
        test::until(&mut rt, |s| s.report.data.is_some());
        assert!(!rt.state.report.data.as_ref().unwrap().laps[0].zones.is_empty());
    }

    #[test]
    fn a_reply_for_a_screen_since_left_is_ignored() {
        let (mut rt, older) = opened(915.0);
        rt.frame(0.0);
        rt.state.show(Route::SavedResults(older));
        while !bg::drain(&mut rt.state) {
            thread::sleep(Duration::from_millis(10));
        }
        assert!(rt.state.report.data.is_none());
    }

    /// A report in a window 360 points wide.
    fn narrow(height: f32, scene: Scene, language: Language) -> Runtime<State> {
        let mut rt = test::app_at((360.0, height), true);
        scene.1(&mut rt.state);
        rt.state.language = language;
        rt
    }

    #[test]
    fn nothing_passes_the_edges_of_360_points() {
        let scenes = [SCENES, lap_chart::SCENES, laps::SCENES, results::SCENES, saved_results::SCENES].concat();
        test::each(&scenes, |scene| {
            for language in [Language::English, Language::Portuguese] {
                let mut rt = narrow(6000.0, *scene, language);
                for scale in [1.0, 1.3, 1.5, 2.0] {
                    rt.set_system_text_scale(scale);
                    rt.frame(0.0);
                    let all = rt.elements();
                    // The tab bar is below.
                    for e in all.iter().filter(|e| e.rect[1] < 5800.0) {
                        let Some(text) = &e.text else { continue };
                        let [x, _, w, _] = e.rect;
                        // A table scrolls once enlarged, or with many sectors; a distance is centred on its place on the axis.
                        let scrolls = std::iter::successors(e.parent, |&i| all[i].parent).any(|i| all[i].scroll_axes[0]);
                        let fits = x >= 15.5 && (x + w <= 344.5 || text.parse::<f32>().is_ok());
                        assert!(
                            (fits || scrolls && (scale > 1.2 || scene.0 == SCENES[0].0)) && !e.text_cut,
                            "{} {scale} {text}: {:?}",
                            scene.0,
                            e.rect
                        );
                    }
                }
            }
        });
    }

    #[test]
    fn a_wide_table_scrolls_sideways_and_the_page_over_it() {
        let mut rt = narrow(1200.0, SCENES[0], Language::English);
        rt.set_system_text_scale(2.0);
        rt.frame(0.0);
        let place = |rt: &Runtime<State>, words: &str| {
            let e = rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| t.contains(words)));
            e.unwrap_or_else(|| panic!("no {words}")).rect
        };
        let (route, [x, y, ..]) = (*rt.state.route(), place(&rt, "vs PB"));
        drag(&mut rt, [330.0, y + 60.0], [-300.0, 0.0]);
        let [moved, same, ..] = place(&rt, "vs PB");
        assert!(moved < x - 50.0 && same == y, "{x} {y}: {moved} {same}");
        let [x, _, w, _] = place(&rt, "S6");
        assert!(x + w <= 344.5, "the last column: {x} {w}");
        drag(&mut rt, [180.0, y + 60.0], [0.0, -100.0]);
        assert!(place(&rt, "vs PB")[1] < y - 50.0);
        assert_eq!((*rt.state.route(), rt.state.report.chosen), (route, None), "no tab swiped to, no lap tapped");
    }
}
