//! The recording, or the replay, as it happens.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, TimeDelta};
use rune::{Align, Cx, El, LiveText, col, el, row, text};
use traced_core::{
    clock::Clock,
    gps::GPSFix,
    imu::{GForceSnapshot, GPeaks},
    speedometer::SpeedometerSnapshot,
    track::{LiveSessionSnapshot, LiveStatus},
};
use uuid::Uuid;

use crate::{
    map::{self, Map},
    prefs::{Choice, MapView},
    recorder::{Handles, Kind, Recorder, Run, waypoint},
    scenes::Scene,
    state::{Route, State},
    theme::{self, GAP, Palette, RADIUS, SMALL_GAP, theme},
    track_view::live_track,
    units::{delta, lap_time},
    widgets,
};

#[derive(Default)]
pub struct Ui {
    /// A replay's without a track, and how much of its path the map was told is behind.
    map: Map,
    passed: Option<usize>,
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
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, live) = (theme(s, cx), &s.recorder.live);
    let Some(run) = &s.recorder.run else {
        let new = widgets::button(p, widgets::Kind::Primary, t!("new-recording"));
        return widgets::page().child(widgets::body(p, t!("not-recording"))).child(new.on_press(|s: &mut State| s.push(Route::Tracks)));
    };
    let replaying = matches!(run.kind, Kind::Replay(..));
    let speed = col()
        .grow(1.0)
        .items_center()
        .child(text("").font(theme::speed()).color(p.fg).live_text_reflow(&live.speed))
        .child(widgets::small(p, s.units.speed_unit()));
    let speed = row().gap(SMALL_GAP).items_center().child(speed).children(run.g.map(|g| widgets::g_dial(p, &live.dial, g.aligned)));
    let stat = |(name, value)| {
        let value = text("").font(theme::tabular(theme::body())).color(p.fg).live_text_reflow(value);
        row().gap(GAP).justify_between().child(widgets::body(p, name).color(p.muted)).child(value)
    };
    let stats = [(t!("stat-top"), &live.top), (t!("stat-avg"), &live.average), (t!("stat-distance"), &live.distance)].map(stat);
    let below = match replaying {
        true => widgets::choices(p, [1.0, 2.0, 5.0, 10.0].map(|x| (x, format!("{x}×"))), run.clock.speed(), |s, x| {
            if let Some(run) = &s.recorder.run {
                run.clock.set_speed(x);
            }
        }),
        false => widgets::note(p, "").live_text_reflow(&live.status),
    };
    let ended = run.ended.then(|| widgets::note(p, if replaying { t!("replay-ended") } else { t!("gps-ended") }));
    // The map has the height left. Once that's none the rest scrolls, but not what's pressed or says to.
    let content = widgets::scroll()
        .child(speed)
        .child(col().gap(4.0).children(stats))
        .child(el().w_full().grow(1.0).min_h(0.0).children(track(s, run, p, cx)))
        .children(run.session.map(|session| panel(p, live, session)));
    let stop = widgets::button(p, widgets::Kind::Stop, if replaying { t!("end-replay") } else { t!("stop") });
    widgets::page().child(content).child(below).children(ended).child(stop.on_press(|s: &mut State| s.stop()))
}

/// Its track, tapped to follow the position or see it whole; else a replay's path on the map.
fn track(s: &State, run: &Run, p: &'static Palette, cx: &mut Cx<State>) -> Option<El> {
    if let Some(track) = live_track(p, cx, &s.recorder, s.live_map) {
        let other = if s.live_map == MapView::Follow { MapView::Overview } else { MapView::Follow };
        let toggle = el().w_full().h_full().role("button").label(other.label()).on_press(move |s: &mut State| s.choose(other));
        return Some(toggle.child(track));
    }
    let Kind::Replay(..) = run.kind else { return None };
    let bare = map::Options { locate: false, search: false };
    let map = map::map(p, &s.live.map, &map::View::default(), bare, |s| &mut s.live.map, |_, _| {});
    Some(col().w_full().h_full().clip_rounded(RADIUS).child(map))
}

/// The lap and sector running, then the last ones and the best.
fn panel(p: &Palette, live: &Handles, session: LiveSessionSnapshot) -> El {
    let centred = |s| widgets::body(p, s).align(Align::Center);
    let pace = |d| if d < TimeDelta::zero() { p.ahead } else { p.behind };
    let last = |time: String, d: Option<_>| {
        let d = d.map(|d| text(delta(d)).font(theme::tabular(theme::h3())).color(pace(d)));
        row().flex_wrap().justify_center().gap(4.0).child(centred(time)).children(d)
    };
    // As wide as `widest`, so that ticking doesn't shift what's around it.
    let clock = |style, widest: &str, value: &LiveText| text(widest).font(style).color(p.fg).live_text(value);
    let running = match session.status {
        LiveStatus::Armed => vec![centred(t!("waiting-for-start"))],
        LiveStatus::Finished => vec![centred(t!("finished"))],
        LiveStatus::InProgress { sector, .. } => {
            let delta = session.delta.map(|d| {
                let value = clock(theme::split(), "+00.00", &live.delta).color(pace(d));
                col().child(widgets::small(p, t!("delta"))).child(value)
            });
            // As the sector on the track.
            let color = p.sectors[sector % 4];
            let name = widgets::h3(p, t!("sector-n", n: sector + 1)).color(color);
            vec![
                centred(t!("lap-n", n: session.laps + 1)),
                row()
                    .flex_wrap()
                    .justify_center()
                    .items_center()
                    .gap(GAP)
                    .child(clock(theme::clock(), "00:00.0", &live.lap))
                    .children(delta),
                row()
                    .justify_center()
                    .items_baseline()
                    .gap(12.0)
                    .child(name)
                    .child(clock(theme::split(), "00:00.0", &live.sector).color(color)),
            ]
        }
    };
    col()
        .gap(4.0)
        .child(widgets::rule(p).mb(GAP - 4.0))
        .children(running)
        .children(session.last_sector.map(|t| last(t!("last-sector", time: lap_time(t.as_seconds_f64())), session.last_sector_delta)))
        .children(session.last_lap.map(|t| last(t!("last-lap", time: lap_time(t.as_seconds_f64())), session.last_lap_delta)))
        .children(session.best.map(|t| centred(t!("best", time: lap_time(t.as_seconds_f64()))).color(p.muted)))
}

/// In the second sector of a lap on the first preset.
pub fn timed(s: &mut State) {
    s.show(Route::Live);
    let track = s.saved_tracks[0].clone();
    let mut run = Run::still(Kind::Recording, Some(track.clone()));
    let (at, ms) = (track.point_at(500.0), TimeDelta::milliseconds);
    run.fix = Some(GPSFix { latitude: at.y(), longitude: at.x(), ..Default::default() });
    run.speed = SpeedometerSnapshot {
        current_speed_ms: 21.1,
        top_speed_ms: 25.6,
        average_speed_ms: 19.4,
        distance_m: 1710.0,
        ..Default::default()
    };
    let peaks = GPeaks { braking: 0.4, accelerating: 0.3, left: 0.9, right: 0.6 };
    run.g = Some(GForceSnapshot { lateral_g: 0.5, longitudinal_g: -0.3, aligned: true, peaks });
    let since = |secs| run.clock.now() - Duration::from_secs_f64(secs);
    run.session = Some(LiveSessionSnapshot {
        status: LiveStatus::InProgress { lap_anchor: since(53.0), sector_anchor: since(13.5), sector: 1 },
        laps: 1,
        last_lap: Some(ms(65_200)),
        last_lap_delta: Some(ms(-640)),
        last_sector: Some(ms(39_400)),
        last_sector_delta: Some(ms(3_640)),
        best: Some(ms(65_200)),
        delta: Some(ms(4_540)),
    });
    s.recorder.run = Some(run);
}

/// `timed`, changed by `f`.
fn with(s: &mut State, f: impl FnOnce(&mut Run)) {
    timed(s);
    f(s.recorder.run.as_mut().expect("just set"));
}

fn status(s: &mut State, status: LiveStatus) {
    with(s, |run| run.session = Some(LiveSessionSnapshot { status, ..Default::default() }));
}

fn replay(run: &mut Run) {
    let track = run.track.as_ref().expect("timed");
    let fixes = (0..40).map(|i| {
        let at = track.point_at(f64::from(i) * 20.0);
        let timestamp = DateTime::UNIX_EPOCH + TimeDelta::seconds(i.into());
        GPSFix { latitude: at.y(), longitude: at.x(), timestamp, ..Default::default() }
    });
    let fixes: Arc<[_]> = fixes.collect();
    run.fix = Some(fixes[25]);
    run.kind = Kind::Replay(Uuid::nil(), fixes);
    run.clock = Clock::replay(2.0);
}

pub const SCENES: &[Scene] = &[
    ("live", timed),
    ("live-whole", |s| {
        timed(s);
        s.live_map = MapView::Overview;
    }),
    ("live-armed", |s| status(s, LiveStatus::Armed)),
    ("live-finished", |s| {
        with(s, |run| run.session.as_mut().expect("timed").status = LiveStatus::Finished);
    }),
    // Neither a track nor an accelerometer.
    ("live-untimed", |s| with(s, |run| (run.track, run.session, run.g) = Default::default())),
    ("live-calibrating", |s| with(s, |run| run.g = Some(Default::default()))),
    ("live-ended", |s| with(s, |run| run.ended = true)),
    ("live-replay", |s| with(s, replay)),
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
            for text_scale in [1.0, 1.5, 2.0] {
                let rt = shown(name, (360.0, 640.0), text_scale);
                let stop = rt.elements().into_iter().rfind(|e| e.role == "button").unwrap();
                let [x, y, w, h] = stop.rect;
                assert!(["Stop", "End replay"].contains(&stop.label.as_deref().unwrap()));
                assert!(x >= 0.0 && x + w <= 360.0 && y > 0.0 && y + h <= 640.0, "{name} at {text_scale}: {:?}", stop.rect);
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
            let (stop, status) = (at(&rt, "Stop"), at(&rt, "GPS off").unwrap());
            for i in 0..=30 {
                let phase = [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended][usize::from(i > 0) + usize::from(i == 30)];
                let t = 1.0 + f64::from(i) * 0.016;
                rt.touch(1, phase, 180.0, 400.0 - 13.0 * i as f32, t);
                rt.frame(t);
            }
            (0..60).for_each(|i| _ = rt.frame(2.0 + f64::from(i) * 0.016));
            for line in ["Last sector", "Last lap", "Best"] {
                let [_, y, _, h] = at(&rt, line).unwrap();
                assert!(y > 0.0 && y + h <= status[1], "{line} at {text_scale}: {y} above {}", status[1]);
            }
            assert_eq!(at(&rt, "Stop"), stop);
        }
    }

    #[test]
    fn the_follow_map_keeps_its_scale_as_the_panel_grows() {
        let scale = |name| {
            let shown = shown(name, (412.0, 915.0), 1.0).elements();
            shown.into_iter().find(|e| e.key.as_deref() == Some("track")).unwrap().rect[2]
        };
        assert!(scale("live") > 300.0);
        assert_eq!(scale("live"), scale("live-armed"));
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
        session.delta = Some(TimeDelta::milliseconds(11_110));
        rt.frame(0.1);
        assert_ne!(rt.state.recorder.live.lap.get(), lap);
        assert_eq!((rects(&rt), rt.stats.commits), (before, commits));
    }

    #[test]
    fn a_tap_switches_the_map_and_is_remembered() {
        let mut rt = shown("live", (412.0, 915.0), 1.0);
        rt.click_by_role("button", &MapView::Overview.label());
        assert!(State::new(rt.state.storage.clone()).live_map == MapView::Overview);
        rt.frame(0.1);
        rt.click_by_role("button", &MapView::Follow.label());
        assert!(rt.state.live_map == MapView::Follow);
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
        let shows = |start: &str| rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.starts_with(start)));
        assert!(shows("Last lap 0:4") && shows("Best 0:4") && shows("Replay finished."));
        rt.click_by_role("button", "End replay");
        assert_eq!(*rt.state.route(), Route::SavedResults(id));
    }
}
