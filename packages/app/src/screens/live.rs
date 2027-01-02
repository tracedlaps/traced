//! The recording, or the replay, as it happens.

use std::{cmp::Ordering, sync::Arc, time::Duration};

use chrono::{DateTime, TimeDelta};
use rune::{Align, Cx, El, LiveText, ScrollSpec, col, el, row, text};
use traced_core::{
    clock::Clock,
    gps::GPSFix,
    imu::{GForceSnapshot, GPeaks},
    speedometer::SpeedometerSnapshot,
    timing::Pace,
    track::{LiveSessionSnapshot, LiveStatus, SectorTime, Track},
};
use uuid::Uuid;

use crate::{
    map::{self, Map},
    recorder::{Handles, Kind, Recorder, Run, waypoint},
    scenes::Scene,
    state::{Route, State},
    theme::{self, CLEAR, GAP, MAX_W, PAD_X, Palette, RADIUS, SMALL_GAP, theme},
    track_view::run_map,
    units::{delta, lap_time, long, sector_time, side},
    widgets,
};

#[derive(Default)]
pub struct Ui {
    /// The way to the start line, or a replay's path without a track.
    map: Map,
    /// How much of the path the map was told is behind.
    passed: Option<usize>,
    /// Where on the way the map was told the run is.
    me: Option<GPSFix>,
}

impl Ui {
    pub fn new(recorder: &Recorder) -> Self {
        let mut ui = Self::default();
        if let Some(Run { kind: Kind::Replay(_, fixes), track: None, .. }) = &recorder.run {
            ui.map.trace(fixes.iter().copied().map(waypoint));
        }
        ui
    }
}

/// Moves the map along with the replay, before each frame.
pub fn poll(s: &mut State) {
    let passed = s.recorder.run.as_ref().and_then(Run::passed);
    if let Some(n) = passed
        && std::mem::replace(&mut s.live.passed, passed) != passed
    {
        s.live.map.replay(n);
    }
    if let Some(run) = &s.recorder.run
        && let Some(track) = approached(run)
        && s.live.me != run.fix
    {
        s.live.me = run.fix;
        let start = track.gates_ordered().next().expect("a track has a start").center;
        s.live.map.approach(run.fix.map(waypoint), track.projection.unproject(start));
    }
}

/// The track whose start line a recording is still on its way to.
fn approached(run: &Run) -> Option<&Arc<Track>> {
    let armed = run.session.as_ref().is_some_and(|s| s.status == LiveStatus::Armed);
    run.track.as_ref().filter(|_| armed && matches!(run.kind, Kind::Recording))
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, live) = (theme(s, cx), &s.recorder.live);
    let Some(run) = &s.recorder.run else {
        let new = widgets::button(p, widgets::Kind::Primary, t!("new-recording"));
        return widgets::page().child(widgets::body(p, t!("not-recording"))).child(new.on_press(|s: &mut State| s.push(Route::Tracks)));
    };
    let replaying = matches!(run.kind, Kind::Replay(..));
    let wide = cx.window_width().min(MAX_W);
    let inset = |e: El| e.w_full().max_w(MAX_W).self_center().px(PAD_X);
    let name = run.track.as_ref().map_or_else(|| t!("speedometer"), |t| t.name.clone());
    let head = row().flex_wrap().justify_between().items_center().gaps(0.0, SMALL_GAP);
    let head = head.child(widgets::h3(p, name).shrink()).children((!replaying).then(|| gps(p, live, &live.gps)));

    let speeds = replaying.then(|| {
        widgets::choices(p, [1.0, 2.0, 5.0, 10.0].map(|x| (x, format!("{x}×"))), run.clock.speed(), |s, x| {
            if let Some(run) = &s.recorder.run {
                run.clock.set_speed(x);
            }
        })
    });
    let ended = run.ended.then(|| widgets::note(p, if replaying { t!("replay-ended") } else { t!("gps-ended") }));
    let stop = match replaying {
        true => widgets::button(p, widgets::Kind::Secondary, t!("end-replay")).min_h(theme::MAIN),
        false => widgets::button(p, widgets::Kind::Stop, t!("stop")),
    };
    let stop = stop.on_press(|s: &mut State| s.stop());

    // All of it fits a phone, either way up; enlarged, it scrolls, but not what's pressed or says to.
    let [top, right, bottom, left] = cx.safe_area();
    let height = cx.window_height() - top - bottom;
    if widgets::wide(cx) {
        let size = [cx.window_width() - left - right, height];
        return match &run.session {
            Some(session) if !replaying => dashboard(p, s, run, session, size, ended, stop),
            _ => halves(p, s, run, size, head.children(ended), speeds, stop),
        };
    }
    let content = match &run.session {
        Some(session) if let Some(track) = approached(run) => {
            let map = el().w_full().grow(1.0).min_h(200.0).child(on_map(p, s, Some(track), false));
            vec![band(p, live, session, 0.0, Band::Under), inset(col().grow(1.0).gap(10.0)).child(map).child(speed(p, s, run, height))]
        }
        Some(session) => {
            let sectors = sectors(p, live, session, !replaying);
            let content = inset(col().grow(1.0).justify_between().gap(10.0));
            let content = if replaying {
                let map = run_map(p, &s.recorder, wide - 2.0 * PAD_X, 0.36 * height);
                let map = map.map(|map| el().grow(1.0).center().child(map));
                content.children(map).children(sectors).child(replayed(p, s, run, session, 92.0))
            } else {
                let last = last_lap(p, session);
                let clocks = row().flex_wrap().justify_between().items_end().gaps(4.0, GAP);
                let clocks = clocks.child(clock(p, live, session, (0.1 * height).clamp(54.0, 84.0), Align::Start)).children(last);
                content.child(clocks).children(sectors).child(speed(p, s, run, height))
            };
            vec![band(p, live, session, (0.366 * wide).min(0.18 * height), if replaying { Band::Beside } else { Band::Under }), content]
        }
        None => {
            let gauge_w = (wide - 2.0 * PAD_X).min(if replaying { 0.39 } else { 0.44 } * height);
            let gauge = widgets::gauge(p, Some((&live.gauge, run.speed, &live.speed)), s.units, gauge_w);
            let path = replaying.then(|| el().w_full().grow(1.0).min_h(150.0).child(on_map(p, s, None, false)));
            let gauge = if replaying { gauge.self_center() } else { el().grow(1.0).center().child(gauge) };
            vec![inset(col().grow(1.0).gap(GAP).child(gauge).children(path).child(untimed(p, live, run)))]
        }
    };
    let content = col().grow(1.0).min_h(0.0).gap(12.0).scroll(ScrollSpec::default()).children(content);
    let below = inset(col()).gap(12.0).children(ended).child(pressed(speeds, stop));
    col().grow(1.0).min_h(0.0).pt(12.0).pb(20.0).gap(10.0).child(inset(head)).child(content).child(below)
}

/// Beside each other, unless enlarged.
fn pressed(speeds: Option<El>, stop: El) -> El {
    let speeds = speeds.map(|e| e.grow(1.3).flex_basis(170.0));
    row().flex_wrap().gap(10.0).children(speeds).child(stop.grow(1.0).flex_basis(130.0))
}

/// A lap on a phone on its side, like a car's: the speed, how far ahead or behind, and the lap, over the sectors.
fn dashboard(
    p: &'static Palette,
    s: &State,
    run: &Run,
    session: &LiveSessionSnapshot,
    [wide, height]: [f32; 2],
    ended: Option<El>,
    stop: El,
) -> El {
    let live = &s.recorder.live;
    let (first, last) = (0.17 * wide, 0.22 * wide);
    let speed = col().w(first).shrink_by(0.0).items_center().justify_between().gap(SMALL_GAP);
    let speed = speed.child(col().items_center().child(digits(p, s, run, 0.72 * first)).child(widgets::small(p, s.units.speed_unit())));
    let speed = speed.children(dial(p, live, run, (0.3 * height).min(first)));
    let middle = wide - first - last - 2.0 * (PAD_X + GAP);
    let band = match approached(run) {
        Some(track) => {
            let map = el().grow(1.0).flex_basis(0.0).min_h(0.0).child(on_map(p, s, Some(track), true));
            col().gap(SMALL_GAP).child(band(p, live, session, 0.0, Band::Under).radius(RADIUS)).child(map)
        }
        None => band(p, live, session, (0.41 * middle).min(0.48 * height), Band::Block).radius(16.0),
    };
    let band = band.grow(1.0).min_w(0.0);
    let lap = col().w(last).shrink_by(0.0).items_end().justify_between().gap(SMALL_GAP);
    let lap = lap
        .child(clock(p, live, session, 0.33 * last, Align::End).items_end())
        .child(gps(p, live, &live.gps))
        .children(ended.map(|e| e.align(Align::End)).or_else(|| last_lap(p, session)));
    let all = row().grow(1.0).gap(GAP).child(speed).child(band).child(lap);
    let all = col().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(all);
    let sectors = sectors(p, live, session, false).map(|e| e.grow(1.0).min_w(0.0));
    let below = row().gap(GAP).justify_end().children(sectors).child(stop.w(last).shrink_by(0.0));
    col().grow(1.0).min_h(0.0).px(PAD_X).py(12.0).gap(12.0).child(all).child(below)
}

/// A replay on a phone on its side, its map on the left; or the speedometer, its ring there.
fn halves(p: &'static Palette, s: &State, run: &Run, [wide, height]: [f32; 2], head: El, speeds: Option<El>, stop: El) -> El {
    let (live, room, replaying) = (&s.recorder.live, 0.5 * wide - PAD_X, speeds.is_some());
    let map = run_map(p, &s.recorder, room, height - 62.0);
    let picture = match map {
        Some(map) => el().center().child(map),
        None if replaying => el().child(on_map(p, s, None, true)),
        None => el().center().child(widgets::gauge(p, Some((&live.gauge, run.speed, &live.speed)), s.units, room.min(1.05 * height))),
    };
    let content = match &run.session {
        Some(session) => vec![
            band(p, live, session, 0.27 * height, Band::Beside).radius(RADIUS),
            col().gap(10.0).children(sectors(p, live, session, false)).child(replayed(p, s, run, session, 72.0)),
        ],
        None => {
            // The ring says it otherwise.
            let speed = replaying
                .then(|| row().items_baseline().gap(6.0).child(digits(p, s, run, 72.0)).child(widgets::small(p, s.units.speed_unit())));
            vec![col().grow(1.0).justify_evenly().gap(GAP).children(speed).child(untimed(p, live, run))]
        }
    };
    let content = col().grow(1.0).min_h(0.0).justify_between().gap(10.0).scroll(ScrollSpec::default()).children(content);
    // Whichever has the room.
    let (over, beside) = if replaying { (Some(head), None) } else { (None, Some(head)) };
    let first = col().gap(10.0).children(over).child(picture.grow(1.0).min_h(0.0));
    widgets::sides(1.0, first, col().gap(10.0).children(beside).child(content).child(pressed(speeds, stop)))
}

/// The GPS, green with a fix, and `text` about it.
pub fn gps(p: &Palette, live: &Handles, text: &LiveText) -> El {
    let dot = |color| el().size(8.0, 8.0).radius(4.0).fill(color);
    let dot = dot(p.muted).shrink_by(0.0).child(dot(p.ahead).live_opacity(&live.fixed));
    row().gap(6.0).items_center().child(dot).child(widgets::small(p, "").live_text_reflow(text).shrink())
}

/// How the delta is set: under what it's about, smaller beside that, or in the middle of a tall block.
#[derive(Clone, Copy, PartialEq)]
enum Band {
    Under,
    Beside,
    Block,
}

/// Ahead of the best or behind it, read at a glance: the whole width in the pace colour. `size` is the number's, up to
/// 10 s.
fn band(p: &Palette, live: &Handles, session: &LiveSessionSnapshot, size: f32, how: Band) -> El {
    let beside = how == Band::Beside;
    let band = col().w_full().px(PAD_X).pt(10.0).pb(12.0).gap(8.0);
    let edge = |s: String, ink| text(s).font(theme::label()).color(ink).wrap().shrink();
    let best = session.best.map(|t| t!("best", time: lap_time(t.as_seconds_f64())));
    let line = |s, ink| {
        let line = if beside { col().grow(1.0).flex_basis(0.0).min_w(80.0) } else { row().justify_between().gap(GAP) };
        line.child(edge(s, ink)).children(best.clone().map(|b| edge(b, ink)))
    };
    let Some(delta) = session.delta.filter(|_| session.status != LiveStatus::Armed) else {
        let says = match session.status {
            LiveStatus::Armed => t!("waiting-for-start"),
            LiveStatus::InProgress { .. } => t!("no-best-yet"),
            LiveStatus::Finished => t!("finished"),
        };
        return match how {
            Band::Block => band.fill(p.card).center().child(widgets::h1(p, says).align(Align::Center)),
            _ => band.fill(p.card).child(line(says, p.fg)),
        };
    };
    let (fill, ink, says) = match side(delta) {
        Ordering::Less => (p.ahead, p.on_pace, t!("ahead-of-best")),
        Ordering::Equal => (p.card, p.fg, t!("level-with-best")),
        Ordering::Greater => (p.behind, p.on_pace, t!("behind-best")),
    };
    let says = if session.status == LiveStatus::Finished { format!("{} · {says}", t!("finished")) } else { says };
    // As wide as the widest of as many digits, so that ticking doesn't shift what's around it.
    let (widest, fits) = if long(delta) { ("−00.00", 0.82) } else { ("−0.00", 1.0) };
    let line_h = 0.84 * size * if beside { 0.66 } else { 1.0 };
    let size = line_h / 0.84 * fits;
    let number = theme::fixed(size, 700.0).tracking(-0.02 * size).lh(line_h);
    let number = text(widest).font(number).color(ink).align(Align::Center).live_text(&live.delta);
    let band = band.fill(fill);
    if beside {
        band.child(row().items_center().gap(SMALL_GAP).child(line(says, ink)).child(number))
    } else {
        let number = if how == Band::Block { el().grow(1.0).center().child(number) } else { number };
        band.child(line(says, ink)).child(number)
    }
}

fn gain(p: &Palette, d: TimeDelta) -> El {
    text(delta(d)).color(p.gap(d))
}

fn title(p: &Palette, s: String) -> El {
    text(s).font(theme::label()).color(p.muted).wrap()
}

/// The lap running.
fn clock(p: &Palette, live: &Handles, session: &LiveSessionSnapshot, size: f32, align: Align) -> El {
    // On its side there's no room for it enlarged.
    let clock = theme::number_to(size, 700.0, if align == Align::End { size } else { 84.0 }).tracking(-1.0);
    let still = |t: Option<TimeDelta>| text(lap_time(t.map_or(0.0, |t| t.as_seconds_f64()))).font(clock).color(p.fg);
    let (name, time) = match session.status {
        LiveStatus::Armed => (t!("lap-n", n: 1usize), still(None).color(p.muted)),
        // As wide as the widest, too.
        LiveStatus::InProgress { .. } => {
            (t!("lap-n", n: session.laps + 1), text("00:00.0").font(clock).color(p.fg).align(align).live_text(&live.lap))
        }
        LiveStatus::Finished => (t!("finished"), still(session.last_lap)),
    };
    col().gap(2.0).child(title(p, name)).child(time)
}

fn last_lap(p: &Palette, session: &LiveSessionSnapshot) -> Option<El> {
    session.last_lap.filter(|_| session.status != LiveStatus::Finished).map(|t| {
        let delta = session.last_lap_delta.map(|d| gain(p, d).font(theme::number(21.0, 600.0)));
        let time = text(lap_time(t.as_seconds_f64())).font(theme::number(32.0, 600.0)).color(p.fg);
        col().items_end().gap(2.0).child(title(p, t!("last-lap-title"))).child(time).children(delta)
    })
}

/// The sector running between the ones beside it, each of those in its pace colour; `tall`, its delta is below its time.
fn sectors(p: &Palette, live: &Handles, session: &LiveSessionSnapshot, tall: bool) -> Option<El> {
    const SHOWN: usize = 3;
    let n = session.sectors.len();
    let [time_size, delta_size] = if tall { [32.0, 20.0] } else { [24.0, 15.0] };
    let current = if let LiveStatus::InProgress { sector, .. } = session.status { Some(sector) } else { None };
    let from = current.unwrap_or(n).saturating_sub(1).min(n.saturating_sub(SHOWN));
    let sector = |k: usize| {
        let (now, done) = (current == Some(k), session.sectors[k].filter(|_| current != Some(k)));
        let (fill, line, ink) = match done {
            _ if now => (p.card, p.fg, p.fg),
            Some(SectorTime { pace: Some(pace), .. }) => (p.pace(pace), CLEAR, p.on_pace),
            Some(_) => (p.card, p.line, p.fg),
            None => (CLEAR, p.line, p.muted),
        };
        let time = |s: String| text(s).font(theme::number_to(time_size, 700.0, 36.0)).color(ink);
        let time = match done {
            _ if now => time("0:00.0".into()).live_text(&live.sector),
            Some(s) => time(sector_time(s.time.as_seconds_f64())),
            None => time("–".into()),
        };
        let small = |s: String| text(s).font(theme::number_to(delta_size, 600.0, 22.0)).color(ink);
        let delta = done.and_then(|s| s.delta).map(|d| small(delta(d)));
        let times = match tall {
            // Its place is kept: the first to come moves nothing.
            true => col().gap(1.0).child(time).child(delta.unwrap_or_else(|| small("\u{a0}".into()))),
            false => row().flex_wrap().justify_between().items_baseline().gaps(0.0, 3.0).child(time).children(delta),
        };
        col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .px(9.0)
            .pt(7.0)
            .pb(8.0)
            .gap(3.0)
            .radius(8.0)
            .fill(fill)
            .border(1.5, line)
            .child(text(t!("sector-n", n: k + 1)).font(theme::text_style(13.0, 600.0)).color(ink).wrap())
            .child(times)
    };
    (n > 1).then(|| row().gap(6.0).children((from..n.min(from + SHOWN)).map(sector)))
}

fn stat(value: &LiveText) -> El {
    text("").live_text_reflow(value)
}

/// The speed alone; three digits are smaller, to leave room for what's beside it.
fn digits(p: &Palette, s: &State, run: &Run, size: f32) -> El {
    let size = size * if s.units.speed_value(run.speed.current_speed_ms).len() > 2 { 0.86 } else { 1.0 };
    let number = theme::fixed(size, 700.0).tracking(-0.02 * size).lh(0.84 * size);
    text("").font(number).color(p.fg).live_text_reflow(&s.recorder.live.speed)
}

/// The speed and the g-dial, beside each other.
fn speed(p: &'static Palette, s: &State, run: &Run, height: f32) -> El {
    let live = &s.recorder.live;
    let speed = row()
        .items_baseline()
        .gap(6.0)
        .child(digits(p, s, run, (0.143 * height).min(120.0)))
        .child(widgets::small(p, s.units.speed_unit()));
    row().justify_between().items_center().gap(SMALL_GAP).child(speed).children(dial(
        p,
        live,
        run,
        (0.176 * height).clamp(widgets::DIAL, 150.0),
    ))
}

/// With a replay's map: the lap, the speed and the g-dial, `size` wide.
fn replayed(p: &'static Palette, s: &State, run: &Run, session: &LiveSessionSnapshot, size: f32) -> El {
    let live = &s.recorder.live;
    let speed = text("").font(theme::number_to(44.0, 700.0, 84.0)).color(p.fg).live_text_reflow(&live.speed);
    let speed = col().gap(2.0).child(title(p, s.units.speed_unit().into())).child(speed);
    let all = row().flex_wrap().justify_between().items_end().gaps(SMALL_GAP, SMALL_GAP);
    all.child(clock(p, live, session, 44.0, Align::Start)).child(speed).children(dial(p, live, run, size))
}

fn dial(p: &'static Palette, live: &Handles, run: &Run, size: f32) -> Option<El> {
    run.g.map(|g| widgets::g_dial(p, &live.dial, g.aligned, size).shrink_by(0.0))
}

/// What the speedometer doesn't show.
fn untimed(p: &'static Palette, live: &Handles, run: &Run) -> El {
    let figures = [
        (t!("stat-top"), &live.top),
        (t!("stat-avg"), &live.average),
        (t!("stat-distance"), &live.distance),
        (t!("stat-time"), &live.time),
    ];
    let figures = widgets::figures(p, 2, 26.0, figures.map(|(name, value)| (name, stat(value)))).grow(1.0).min_w(0.0);
    row().gap(18.0).items_center().child(figures).children(dial(p, live, run, widgets::DIAL))
}

/// The way to `track`'s start line, or a replay's path without one, on the map.
fn on_map(p: &'static Palette, s: &State, track: Option<&Arc<Track>>, wide: bool) -> El {
    let bare = map::Options { locate: false, search: false, draw: false, column: wide };
    let view = map::View { overlay: track.cloned(), ..Default::default() };
    let map = map::map(p, &s.live.map, &view, bare, |s| &mut s.live.map, |_, _| {});
    col().w_full().h_full().clip_rounded(RADIUS).child(map)
}

/// In the second sector of a lap on the first preset.
pub fn timed(s: &mut State) {
    s.show(Route::Live);
    let track = s.saved_tracks[0].clone();
    let mut run = Run::still(Kind::Recording, Some(track.clone()));
    let (at, ms) = (track.point_at(500.0), TimeDelta::milliseconds);
    let ahead = track.point_at(505.0);
    let heading = ((ahead.x() - at.x()) * at.y().to_radians().cos()).atan2(ahead.y() - at.y());
    let heading_deg = Some(heading.to_degrees() as f32);
    run.fix = Some(GPSFix { latitude: at.y(), longitude: at.x(), heading_deg, ..Default::default() });
    run.speed = SpeedometerSnapshot {
        elapsed: Duration::from_secs(145),
        current_speed_ms: 21.1,
        top_speed_ms: 25.6,
        average_speed_ms: 19.4,
        distance_m: 1710.0,
    };
    let peaks = GPeaks { braking: 0.4, accelerating: 0.3, left: 0.9, right: 0.6 };
    run.g = Some(GForceSnapshot { lateral_g: 0.5, longitudinal_g: -0.3, aligned: true, peaks });
    let since = |secs| run.clock.now() - Duration::from_secs_f64(secs);
    run.session = Some(LiveSessionSnapshot {
        status: LiveStatus::InProgress { lap_anchor: since(53.0), sector_anchor: since(13.5), sector: 1 },
        laps: 3,
        last_lap: Some(ms(61_200)),
        last_lap_delta: Some(ms(420)),
        last_sector: Some(ms(39_400)),
        last_sector_delta: Some(ms(-270)),
        best: Some(ms(60_800)),
        delta: Some(ms(-510)),
        sectors: [Some(sector(39_400, -270, Pace::Fastest)), None, None].into(),
    });
    s.recorder.run = Some(run);
}

fn sector(time: i64, delta: i64, pace: Pace) -> SectorTime {
    SectorTime { time: TimeDelta::milliseconds(time), delta: Some(TimeDelta::milliseconds(delta)), pace: Some(pace) }
}

/// `timed`, changed by `f`.
fn with(s: &mut State, f: impl FnOnce(&mut Run)) {
    timed(s);
    f(s.recorder.run.as_mut().expect("just set"));
}

fn status(s: &mut State, status: LiveStatus) {
    with(s, |run| run.session = Some(LiveSessionSnapshot { status, sectors: [None; 3].into(), ..Default::default() }));
}

fn behind(run: &mut Run) {
    let session = run.session.as_mut().expect("timed");
    session.delta = Some(TimeDelta::milliseconds(4_540));
    let LiveStatus::InProgress { sector: at, .. } = &mut session.status else { return };
    *at = 2;
    session.sectors = [Some(sector(39_400, -110, Pace::Ahead)), Some(sector(20_100, 4_650, Pace::Behind)), None].into();
}

fn replay(run: &mut Run) {
    let track = run.track.as_ref().expect("timed");
    let fixes = (0..40).map(|i| {
        let at = track.point_at(f64::from(i) * 20.0);
        let timestamp = DateTime::UNIX_EPOCH + TimeDelta::seconds(i.into());
        GPSFix { latitude: at.y(), longitude: at.x(), timestamp, ..Default::default() }
    });
    let fixes: Arc<[_]> = fixes.collect();
    run.fix = Some(GPSFix { heading_deg: run.fix.and_then(|f| f.heading_deg), ..fixes[25] });
    run.kind = Kind::Replay(Uuid::nil(), fixes);
    run.clock = Clock::replay(2.0);
}

pub const SCENES: &[Scene] = &[
    ("live", timed),
    ("live-armed", |s| status(s, LiveStatus::Armed)),
    ("live-behind", |s| with(s, behind)),
    // The widest it gets: over 10 s behind, sectors over a minute, at over 100.
    ("live-wide", |s| {
        with(s, |run| {
            behind(run);
            run.speed.current_speed_ms = 40.0;
            let session = run.session.as_mut().expect("timed");
            session.delta = Some(TimeDelta::milliseconds(14_540));
            session.sectors = [session.sectors[0], Some(sector(80_100, 14_650, Pace::Behind)), None].into();
        });
    }),
    ("live-level", |s| with(s, |run| run.session.as_mut().expect("timed").delta = Some(TimeDelta::milliseconds(3)))),
    // Nothing to compare with yet.
    ("live-first", |s| {
        with(s, |run| {
            let session = run.session.take().expect("timed");
            let sectors = [Some(SectorTime { delta: None, pace: None, ..sector(39_400, 0, Pace::Ahead) }), None, None].into();
            run.session = Some(LiveSessionSnapshot { status: session.status, sectors, ..Default::default() });
        });
    }),
    ("live-finished", |s| {
        with(s, |run| {
            let session = run.session.as_mut().expect("timed");
            session.status = LiveStatus::Finished;
            session.sectors = [sector(20_100, -270, Pace::Fastest), sector(19_800, -110, Pace::Ahead), sector(21_300, 800, Pace::Behind)]
                .map(Some)
                .into();
        });
    }),
    // Neither a track nor an accelerometer.
    ("live-untimed", |s| with(s, |run| (run.track, run.session, run.g) = Default::default())),
    ("live-calibrating", |s| with(s, |run| run.g = Some(Default::default()))),
    ("live-ended", |s| with(s, |run| run.ended = true)),
    ("live-replay", |s| with(s, replay)),
    ("live-replay-behind", |s| {
        with(s, |run| {
            behind(run);
            replay(run);
        });
    }),
    // A road, and all there is to say.
    ("live-replay-ended", |s| {
        with(s, |run| {
            let session = run.session.as_mut().expect("timed");
            (session.status, session.delta) = (LiveStatus::Finished, Some(TimeDelta::milliseconds(25_760)));
            session.sectors = [(41_500, 5_710), (37_000, 8_010), (53_000, 12_040)].map(|(t, d)| Some(sector(t, d, Pace::Behind))).into();
            replay(run);
            run.ended = true;
        });
        s.recorder.run.as_mut().expect("timed").track = Some(s.saved_tracks[1].clone());
    }),
    ("live-replay-untimed", |s| {
        with(s, |run| {
            replay(run);
            (run.track, run.session) = (None, None);
        });
        s.show(Route::Live);
    }),
    ("live-none", |s| s.show(Route::Live)),
];

#[cfg(test)]
mod tests {
    use rune::{Runtime, TouchPhase};

    use super::*;
    use crate::test;

    fn shown(name: &str, size: (f32, f32), text_scale: f32) -> Runtime<State> {
        let mut rt = test::app_at(size, true);
        rt.set_system_text_scale(text_scale);
        SCENES.iter().find(|(n, _)| *n == name).unwrap().1(&mut rt.state);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn stop_stays_on_screen() {
        for (name, _) in SCENES.iter().filter(|(name, _)| *name != "live-none") {
            for (size, text_scale) in
                [(360.0, 640.0), (640.0, 320.0)].into_iter().flat_map(|size| [1.0, 1.5, 2.0].map(|scale| (size, scale)))
            {
                let rt = shown(name, size, text_scale);
                let stop = rt.elements().into_iter().rfind(|e| e.role == "button").unwrap();
                let [x, y, w, h] = stop.rect;
                assert!(["Stop", "End replay"].contains(&stop.label.as_deref().unwrap()));
                assert!(x >= 0.0 && x + w <= size.0 && y > 0.0 && y + h <= size.1, "{name} {size:?} at {text_scale}: {:?}", stop.rect);
            }
        }
    }

    #[test]
    fn what_doesnt_fit_is_scrolled_to() {
        for text_scale in [1.3, 1.5] {
            let mut rt = shown("live", (360.0, 640.0), text_scale);
            let at = |rt: &Runtime<State>, start: &str| {
                rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| t.starts_with(start))).map(|e| e.rect)
            };
            let stop = at(&rt, "Stop").unwrap();
            for i in 0..=30 {
                let phase = [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended][usize::from(i > 0) + usize::from(i == 30)];
                let t = 1.0 + f64::from(i) * 0.016;
                rt.touch(1, phase, 180.0, 400.0 - 13.0 * i as f32, t);
                rt.frame(t);
            }
            (0..60).for_each(|i| _ = rt.frame(2.0 + f64::from(i) * 0.016));
            for line in ["1:01.2", "Sector 3", "km/h"] {
                let [_, y, _, h] = at(&rt, line).unwrap();
                assert!(y > 0.0 && y + h <= stop[1], "{line} at {text_scale}: {y} above {}", stop[1]);
            }
            assert_eq!(at(&rt, "Stop"), Some(stop));
        }
    }

    #[test]
    fn all_of_it_fits_a_phone_and_only_a_replay_has_a_map() {
        // The smaller is 360 by 792, less its bars.
        for size in [(360.0, 728.0), (412.0, 850.0)] {
            for (name, last) in [
                ("live", "km/h"),
                ("live-armed", "km/h"),
                ("live-behind", "km/h"),
                ("live-wide", "km/h"),
                ("live-first", "km/h"),
                ("live-replay", "0:53"),
                ("live-replay-behind", "0:53"),
                ("live-replay-ended", "76"),
                ("live-replay-untimed", "1.71 km"),
            ] {
                let all = shown(name, size, 1.0).elements();
                let rect = |words: &str| all.iter().find(|e| e.text.as_ref().is_some_and(|t| t.starts_with(words))).unwrap().rect;
                let stop = all.iter().rfind(|e| e.role == "button").unwrap().rect;
                let [_, y, _, h] = rect(last);
                assert!(y > 0.0 && y + h <= stop[1], "{name} {size:?}: {y}+{h} over {stop:?}");
                for e in all.iter().filter(|e| e.text.is_some()) {
                    assert!(e.rect[0] >= 0.0 && e.rect[0] + e.rect[2] <= size.0, "{name} {size:?}: {:?} {:?}", e.text, e.rect);
                }
                let map = all.iter().find(|e| e.role == "img" && e.rect[2] > 200.0).map(|e| e.rect[3]);
                assert!(
                    map.is_none_or(|h| h > 200.0) && map.is_some() == (name.starts_with("live-replay") && name != "live-replay-untimed"),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn all_of_it_fits_a_phone_on_its_side() {
        // The smaller is 792 by 360, less the camera's side and its bars.
        for size in [(752.0, 320.0), (870.0, 390.0)] {
            for (name, _) in SCENES.iter().filter(|(name, _)| *name != "live-none") {
                let rt = shown(name, size, 1.0);
                let (all, replay) = (rt.elements(), name.starts_with("live-replay"));
                for e in all.iter().filter(|e| e.text.is_some()) {
                    let [x, y, w, h] = e.rect;
                    assert!(x >= 0.0 && x + w <= size.0 && y >= 0.0 && y + h <= size.1, "{name} {size:?}: {:?} {:?}", e.text, e.rect);
                }
                // Nothing's scrolled under what's pressed.
                let stop = all.iter().rfind(|e| e.role == "button").unwrap().rect;
                for e in all.iter().filter(|e| e.text.is_some() && e.rect[0] + e.rect[2] > stop[0] && e.rect[1] < stop[1]) {
                    assert!(e.rect[1] + e.rect[3] <= stop[1], "{name} {size:?}: {:?} {:?} over {stop:?}", e.text, e.rect);
                }
                let map = all.iter().any(|e| e.role == "application" || e.role == "img" && e.rect[2] > 250.0);
                let cut = all.iter().any(|e| e.role == "application" && e.rect[1] + e.rect[3] > stop[1]);
                assert!(replay || !cut, "{name} {size:?}: the map's cut");
                let buttons: Vec<_> = ["Streets", "My location", "Fit track"]
                    .iter()
                    .filter_map(|l| all.iter().find(|e| e.role == "button" && e.label.as_deref() == Some(l)).map(|e| e.rect))
                    .collect();
                assert!(buttons.windows(2).all(|b| b[0][0] == b[1][0] && b[0][1] + b[0][3] < b[1][1]), "{name} {size:?}: {buttons:?}");
                assert_eq!(map, replay || *name == "live-armed", "{name}");
            }
        }
    }

    #[test]
    fn the_way_to_the_line_is_on_the_map_until_its_crossed() {
        for size in [(360.0, 728.0), (752.0, 320.0)] {
            let mut rt = shown("live-armed", size, 1.0);
            let map = |rt: &Runtime<State>| rt.elements().into_iter().any(|e| e.role == "application");
            assert!(map(&rt) && test::says(&rt, "Waiting") && rt.state.live.me == rt.state.recorder.run.as_ref().unwrap().fix);
            let run = rt.state.recorder.run.as_mut().unwrap();
            let now = run.clock.now();
            run.session.as_mut().unwrap().status = LiveStatus::InProgress { lap_anchor: now, sector_anchor: now, sector: 0 };
            rt.invalidate();
            rt.frame(1.0);
            assert!(!map(&rt) && !test::says(&rt, "Waiting"));
        }
    }

    #[test]
    fn level_with_the_best_is_neither_ahead_nor_behind() {
        let rt = shown("live-level", (412.0, 915.0), 1.0);
        assert!(
            test::says(&rt, "Level with your best") && !test::says(&rt, "Behind") && rt.state.recorder.live.delta.get().as_ref() == "0.00"
        );
    }

    #[test]
    fn ticking_moves_nothing() {
        let mut rt = shown("live", (412.0, 915.0), 1.0);
        let rects = |rt: &Runtime<State>| rt.elements().into_iter().map(|e| e.rect).collect::<Vec<_>>();
        let (before, commits, lap) = (rects(&rt), rt.stats.commits, rt.state.recorder.live.lap.get());
        let run = rt.state.recorder.run.as_mut().unwrap();
        let since = |secs| run.clock.now() - Duration::from_secs_f64(secs);
        let session = run.session.as_mut().unwrap();
        session.status = LiveStatus::InProgress { lap_anchor: since(671.1), sector_anchor: since(611.1), sector: 1 };
        session.delta = Some(TimeDelta::milliseconds(-9_110));
        rt.frame(0.1);
        assert_ne!(rt.state.recorder.live.lap.get(), lap);
        assert_eq!((rects(&rt), rt.stats.commits), (before, commits));
    }

    #[test]
    fn a_replay_without_a_track_moves_on_the_map_without_rebuilds() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        let track = rt.state.saved_tracks[0].clone();
        let id = test::saved_drive(&mut rt.state, &track, 60);
        rt.state.replay(id, None, None);
        test::until(&mut rt, |s| s.live.passed.is_some_and(|n| n > 1));
        rt.state.recorder.run.as_ref().unwrap().clock.set_speed(20.0);
        let (commits, passed) = (rt.stats.commits, rt.state.live.passed);
        test::until(&mut rt, |s| s.live.passed > passed.map(|n| n + 10));
        assert!(rt.stats.commits - commits < 5, "{}", rt.stats.commits - commits);
        test::until(&mut rt, |s| s.live.passed == Some(60));
    }

    #[test]
    fn a_replay_is_sped_up_and_ended_by_touch() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        let track = rt.state.saved_tracks[0].clone();
        let id = test::saved_drive(&mut rt.state, &track, 130);
        rt.state.replay(id, Some(track), None);
        test::until(&mut rt, |s| *s.route() == Route::Live);
        rt.click_by_role("button", "10×");
        let clock = rt.state.recorder.run.as_ref().unwrap().clock.clone();
        assert_eq!(clock.speed(), 10.0);
        clock.set_speed(100.0);
        test::until(&mut rt, |s| s.recorder.run.as_ref().unwrap().ended);
        assert!(["Best 0:4", "Replay finished."].iter().all(|s| test::says(&rt, s)));
        rt.click_by_role("button", "End replay");
        assert_eq!(*rt.state.route(), Route::SavedResults(id));
    }
}
