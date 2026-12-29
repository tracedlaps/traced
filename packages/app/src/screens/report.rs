//! What a session came to, live or saved: its stats, laps, where the chosen one braked, and its charts.
//! The fixes are read and the braking found once, off the UI thread; the rest shows meanwhile.

use std::{f64::consts::TAU, sync::Arc};

use chrono::{DateTime, TimeDelta, Utc};
use rune::{Cx, El, GridTrack, LineCap, Path, Tx, col, el, row, text};
use tokio::task::spawn_blocking;
use traced_core::{
    braking::{BrakingZone, braking_zones},
    gps::GPSFix,
    imu::{GForces, GPeaks},
    recorder::RecordingSummary,
    speedometer::SpeedometerSnapshot,
    timing::{along_lap, best_lap},
    track::{Boundary, Lap, Session, Track, TrackShape, Waypoint},
};
use uuid::Uuid;

use super::lap_chart::{self, Quantity};
use crate::{
    bg,
    layout::{Layout, SvgPoint, svg_point},
    scenes::Scene,
    state::{Route, State},
    storage::Storage,
    theme::{self, GAP, MAX_W, PAD_X, Palette, theme},
    track_view::track_view,
    units::{Units, delta, lap_time},
    widgets::{self, icon, icons},
};

#[derive(Default)]
pub struct Ui {
    /// The lap tapped.
    chosen: Option<usize>,
    /// The reply awaited: one for a screen since left matches nothing.
    wanted: Option<Arc<()>>,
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
    laps: Vec<Driven>,
    /// The track's best lap.
    pb: Driven,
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
                None => fixes.iter().map(|f| Waypoint::new(f.longitude, f.latitude)).collect(),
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

pub fn view(s: &State, cx: &mut Cx<State>, fixes: Fixes, speed: SpeedometerSnapshot, session: Option<&Session>, g: Option<&GForces>) -> El {
    let (p, units) = (theme(s, cx), s.units);
    let laps = session.map_or(&[][..], Session::laps);
    let track = track_of(&s.saved_tracks, session);
    let best = session.and_then(|x| best_lap(&s.recordings, x.track_id)).map(|(_, lap)| lap);
    // The fastest clean lap until one is tapped.
    let shown = s
        .report
        .chosen
        .filter(|&i| i < laps.len())
        .or_else(|| (0..laps.len()).filter(|&i| !laps[i].gps_gap).min_by_key(|&i| laps[i].duration()));
    // The shown lap, and the best to compare it with unless it is the best.
    let driven = s
        .report
        .data
        .as_deref()
        .zip(shown)
        .and_then(|(data, i)| Some((i, data.laps.get(i)?, best.filter(|&b| *b != laps[i]).map(|_| &data.pb))));
    let pb_zones = driven.and_then(|(.., pb)| pb).map_or(&[][..], |pb| &pb.zones);

    let mut stats = vec![
        (t!("stat-top"), units.speed(speed.top_speed_ms)),
        (t!("stat-avg"), units.speed(speed.average_speed_ms)),
        (t!("stat-distance"), units.distance(speed.distance_m)),
        (t!("stat-time"), lap_time(speed.elapsed.as_secs_f64())),
    ];
    if let Some(GForces { peaks, .. }) = g {
        stats.extend([
            (t!("g-braking"), format!("{:.2} g", peaks.braking)),
            (t!("g-accelerating"), format!("{:.2} g", peaks.accelerating)),
            (t!("g-lateral"), format!("{:.2} g · {:.2} g", peaks.left, peaks.right)),
        ]);
    }
    let of = match &fixes {
        Fixes::Stopped(summary) => format!("{:p}", Arc::as_ptr(summary)),
        Fixes::Saved(id) => id.to_string(),
    };
    let owned = session.cloned();
    let mut report = col()
        .key(format!("report-{of}-{:?}", session.map(|x| x.track_id)))
        .gap(GAP)
        .on_mount(move |s: &mut State, tx: &mut Tx| {
            tx.live_only();
            load(s, fixes.clone(), owned.clone());
        })
        .child(widgets::stats(p, stats))
        .children((session.is_some() && laps.is_empty()).then(|| widgets::body(p, t!("no-completed-laps"))))
        .children(best.filter(|&b| laps.contains(b)).map(|_| widgets::h3(p, t!("personal-best")).color(p.accent)))
        .children((!laps.is_empty()).then(|| lap_table(p, laps, best, g, shown)))
        .children(track.map(|t| braking_map(p, cx, t, driven.map_or(&[][..], |(_, lap, _)| &lap.zones), pb_zones)));
    if let Some((i, lap, pb)) = driven {
        let chart = |quantity| lap_chart::view(p, units, &s.lap_chart, quantity, i + 1, lap, pb);
        report = report
            .children([Quantity::Speed, Quantity::Elevation].into_iter().filter_map(chart))
            .child(widgets::h2(p, t!("braking-zones", lap: i + 1)))
            .child(match lap.zones.is_empty() {
                true => widgets::body(p, t!("no-braking-zones")),
                false => braking_table(p, units, &lap.zones, pb_zones),
            });
    }
    report
}

fn cell(p: &Palette, s: impl Into<String>) -> El {
    widgets::body(p, s).font(theme::tabular(theme::body()))
}

/// A gain or loss, in the pace colours; `None` is neither.
fn pace(p: &Palette, s: String, ahead: Option<bool>) -> El {
    let color = ahead.map_or(p.fg, |ahead| if ahead { p.ahead } else { p.behind });
    widgets::body(p, s).font(theme::tabular(theme::h3())).color(color)
}

/// Columns as wide as their cells need, wrapped to fit; still too wide, it scrolls sideways.
/// With `on`, a tap picks a row, and `shown`'s is filled.
fn table(
    p: &Palette,
    head: Vec<String>,
    rows: impl Iterator<Item = Vec<El>>,
    shown: Option<usize>,
    on: Option<fn(&mut State, usize)>,
) -> El {
    let n = head.len();
    let head = head.into_iter().map(|h| widgets::body(p, h).color(p.muted)).collect();
    let mut grid = col().w_fit().min_w_frac(1.0).grid_columns(&vec![GridTrack::auto(); n]);
    for (r, cells) in std::iter::once(head).chain(rows).enumerate() {
        let i = r.checked_sub(1);
        let back = col().justify_end().grid_place(0, n, r, 1).child(widgets::rule(p));
        grid = grid.child(if i.is_some() && i == shown { back.fill(p.line) } else { back });
        grid = grid.children(cells.into_iter().enumerate().map(|(c, cell)| col().px(4.0).py(9.0).grid_place(c, 1, r, 1).child(cell)));
        // Over the cells, so a press anywhere on the row is its own.
        if let Some((i, on)) = i.zip(on) {
            let hit = el().grid_place(0, n, r, 1).role("button").label(t!("lap-n", n: i + 1)).a11y_selected(shown == Some(i));
            grid = grid.child(hit.on_press(move |s: &mut State| on(s, i)));
        }
    }
    col().scroll_x().scroll_edge_fade(24.0).child(grid)
}

fn lap_table(p: &Palette, laps: &[Lap], best: Option<&Lap>, g: Option<&GForces>, shown: Option<usize>) -> El {
    let head = ["#".into(), t!("stat-time"), t!("pb"), t!("splits")].into_iter().chain(g.map(|_| t!("g-lap"))).collect();
    let rows = laps.iter().enumerate().map(|(i, lap)| {
        let gap = lap.gps_gap.then(|| el().role("img").label(t!("gps-gap")).child(icon(icons::WARNING, 14.0, p.accent)));
        let time = row().gap(4.0).items_center().child(cell(p, lap_time(lap.duration().as_seconds_f64()))).children(gap);
        let pb = match best {
            Some(b) if b == lap => widgets::h3(p, t!("pb")).color(p.accent),
            Some(b) => pace(p, delta(lap.delta(b)), Some(lap.delta(b) < TimeDelta::zero())),
            None => el(),
        };
        // No-break space, so a wrapped line never starts with the dot; many sectors go two to a line.
        let splits: Vec<_> = lap.splits().map(|s| lap_time(s.as_seconds_f64())).collect();
        let lines = splits.chunks(if splits.len() > 3 { 2 } else { 3 }).map(|line| line.join("\u{a0}· "));
        let mut cells = vec![cell(p, (i + 1).to_string()), time, pb, cell(p, lines.collect::<Vec<_>>().join("\n"))];
        cells.extend(g.and_then(|g| g.laps.get(i)).map(|k| cell(p, format!("{:.1} · {:.1}", k.braking, k.left.max(k.right)))));
        cells
    });
    table(p, head, rows, shown, Some(|s, i| s.report.chosen = Some(i)))
}

fn braking_table(p: &Palette, units: Units, zones: &[BrakingZone], pb: &[BrakingZone]) -> El {
    let compare = !pb.is_empty();
    let head = ["#".into(), t!("braking-at"), t!("braking-speeds"), t!("braking-peak")]
        .into_iter()
        .chain(compare.then(|| t!("braking-vs-pb")))
        .collect();
    let rows = zones.iter().enumerate().map(|(n, z)| {
        let speeds = format!("{} → {}", units.speed_value(z.entry_ms), units.speed(z.exit_ms));
        let mut cells =
            vec![cell(p, (n + 1).to_string()), cell(p, units.length(z.at_m)), cell(p, speeds), cell(p, format!("{:.2} g", z.peak_g))];
        // Braking later than the PB is ahead.
        cells.extend(compare.then(|| {
            z.counterpart(pb).map_or_else(el, |other| {
                let later = z.at_m - other.at_m;
                let sign = if later < 0.0 { "−" } else { "+" };
                pace(p, format!("{sign}{}", units.length(later.abs())), (later.abs() >= 1.0).then_some(later > 0.0))
            })
        }));
        cells
    });
    table(p, head, rows, None, None)
}

/// The track with each braking zone where it was driven, numbered at its braking point, and the PB's braking points as rings.
fn braking_map(p: &'static Palette, cx: &mut Cx<State>, track: &Arc<Track>, zones: &[BrakingZone], pb: &[BrakingZone]) -> El {
    let layout = Layout::new(track);
    let [x, y, w, h] = layout.view_box;
    // Whole and no taller than 45% of the window: sized here, so the numbers can be placed on it.
    let width = (cx.window_width().min(MAX_W) - 2.0 * PAD_X).min((w / h) as f32 * cx.window_height() * 0.45);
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
            let digits = text(n.to_string()).font(theme::text_style(1.3 * radius, 700.0)).color(p.on_accent);
            let at = [(px - x) as f32 * scale - radius, (py - y) as f32 * scale - radius];
            el().size(2.0 * radius, 2.0 * radius).radius(radius).center().fill(p.stop).absolute(at[0], at[1]).child(digits)
        })
        .collect();
    let drawn = track_view(p, track, None, move |mut shape, fit| {
        for &ring in &rings {
            let circle = Path::arc(fit.at(ring), r as f32 * fit.scale, 0.0, TAU as f32);
            shape = shape.stroke_path(&circle, 2.0, LineCap::Butt, p.muted);
        }
        for path in &paths {
            shape = shape.stroke(path.iter().map(|&at| fit.at(at)).collect::<Vec<_>>(), 6.0, p.stop);
        }
        shape
    });
    el().size(width, width * (h / w) as f32).self_center().child(drawn.w_full().h_full()).children(numbers)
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
        (Route::SavedResults(id), _) => (s.recordings.iter().find(|r| r.id == id).and_then(|r| r.session.clone()), Fixes::Saved(id)),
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
    s.report.chosen = Some(0);
})];

#[cfg(test)]
pub mod tests {
    use std::{thread, time::Duration};

    use rune::{Runtime, TouchPhase};

    use super::*;
    use crate::{
        prefs::Language,
        screens::{results, saved_results},
        test,
    };

    /// Whether some text on screen holds `s`.
    pub fn says(rt: &Runtime<State>, s: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.contains(s)))
    }

    /// A finger from `from`, moved `by` over a few frames, then lifted.
    pub fn drag(rt: &mut Runtime<State>, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) {
        for i in 0..=7 {
            let k = i.min(6) as f32 / 6.0;
            let phase = match i {
                0 => TouchPhase::Started,
                7 => TouchPhase::Ended,
                _ => TouchPhase::Moved,
            };
            rt.touch(1, phase, x + dx * k, y + dy * k, rt.clock());
            rt.frame(0.016);
        }
    }

    /// The older of two sessions, opened from History in a window `height` tall.
    pub fn opened(height: f32) -> (Runtime<State>, Uuid) {
        let mut rt = test::app_at((412.0, height), true);
        let (older, _) = sessions(&mut rt.state);
        rt.state.show(Route::History);
        rt.state.push(Route::SavedResults(older));
        (rt, older)
    }

    #[test]
    fn braking_is_worked_out_off_the_ui_thread_and_a_tapped_lap_shown() {
        let (mut rt, _) = opened(915.0);
        rt.frame(0.0);
        assert!(rt.state.report.data.is_none() && says(&rt, "Splits") && !says(&rt, "Braking zones"));
        test::until(&mut rt, |s| s.report.data.is_some());
        rt.frame(1.0);
        assert!(says(&rt, "Braking zones · lap 2") && says(&rt, "vs PB"), "the fastest of its laps, against the other session's");
        rt.click_by_role("button", "Lap 1");
        assert!(says(&rt, "Braking zones · lap 1"));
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
        let scenes = [SCENES, lap_chart::SCENES, results::SCENES, saved_results::SCENES].concat();
        for scene in scenes {
            for language in [Language::English, Language::Portuguese] {
                let mut rt = narrow(6000.0, scene, language);
                for scale in [1.0, 1.3, 1.5, 2.0] {
                    rt.set_system_text_scale(scale);
                    rt.frame(0.0);
                    let all = rt.elements();
                    // The tab bar is below.
                    for e in all.iter().filter(|e| e.rect[1] < 5800.0) {
                        let Some(text) = &e.text else { continue };
                        let [x, _, w, _] = e.rect;
                        // A table scrolls once enlarged; a distance is centred on its place on the axis.
                        let scrolls = std::iter::successors(e.parent, |&i| all[i].parent).any(|i| all[i].scroll_axes[0]);
                        let fits = x >= 15.5 && (x + w <= 344.5 || text.parse::<f32>().is_ok());
                        assert!((fits || scrolls && scale > 1.2) && !e.text_cut, "{} {scale} {text}: {:?}", scene.0, e.rect);
                    }
                }
            }
        }
    }

    #[test]
    fn a_wide_table_scrolls_sideways_and_the_page_over_it() {
        let mut rt = narrow(2000.0, SCENES[0], Language::English);
        rt.set_system_text_scale(2.0);
        rt.frame(0.0);
        let place = |rt: &Runtime<State>, words: &str| {
            let e = rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| t.contains(words)));
            e.unwrap_or_else(|| panic!("no {words}")).rect
        };
        let (route, [x, y, ..]) = (*rt.state.route(), place(&rt, "Splits"));
        drag(&mut rt, [300.0, y + 60.0], [-200.0, 0.0]);
        let [moved, same, ..] = place(&rt, "Splits");
        assert!(moved < x - 50.0 && same == y, "{x} {y}: {moved} {same}");
        let [x, _, w, _] = place(&rt, "Lat g");
        assert!(x + w <= 344.5, "the last column: {x} {w}");
        drag(&mut rt, [180.0, y + 60.0], [0.0, -100.0]);
        assert!(place(&rt, "Splits")[1] < y - 50.0);
        assert_eq!((*rt.state.route(), rt.state.report.chosen), (route, Some(0)), "no tab swiped to, no lap tapped");
    }
}
