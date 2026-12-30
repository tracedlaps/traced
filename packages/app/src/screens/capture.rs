//! Traces a drive or walk on the map, then opens it in the editor to place gates and save.
//! Leaving the screen before Stop discards it.

use std::sync::Arc;

use rune::{Cx, El, LiveText, col, row, text};
use traced_core::{
    gps::{GPSFix, GpsError},
    track::Waypoint,
};

use super::editor::{self, button, buttons, over_sheet};
use crate::{
    bg,
    draft::Draft,
    map::{self, Map, Options, View},
    platform::Permission,
    recorder::{self, Run, refusal, waypoint},
    scenes::Scene,
    state::{Route, State},
    theme::{self, GAP, theme},
    widgets::{self, Kind, Press},
};

pub struct Ui {
    map: Map,
    /// What the map has of the run.
    path: Arc<[Waypoint]>,
    me: Option<GPSFix>,
    distance: LiveText,
    /// Stopped, and looking up what to call it.
    stopping: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self { map: Map::default(), path: Arc::default(), me: None, distance: LiveText::new(""), stopping: false }
    }
}

/// The map, with the run as far as it is: asked for before each frame, so a fix rebuilds nothing.
fn map(s: &mut State) -> &mut Map {
    let ui = &mut s.capture;
    if let Some(run) = &s.recorder.run {
        // It's simplified again with each fix, so not only longer.
        if !Arc::ptr_eq(&run.trace, &ui.path) {
            ui.path = run.trace.clone();
            ui.map.draw(ui.path.iter().copied());
        }
        if run.fix != ui.me {
            ui.me = run.fix;
            ui.map.follow(run.fix.map(waypoint));
        }
    }
    if !ui.stopping {
        let driven = s.recorder.run.as_ref().map_or(0.0, |run| run.speed.distance_m);
        ui.distance.set(s.units.length(driven));
    }
    &mut ui.map
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, ui, recorder) = (theme(s, cx), &s.capture, &s.recorder);
    let hint = match (&recorder.run, &recorder.refused) {
        _ if ui.stopping => Some(t!("finishing")),
        (Some(_), _) => Some(t!("record-hint")),
        (None, None) => Some(t!("starting-gps")),
        (None, Some(_)) => None,
    };
    let refused = recorder.refused.as_ref().into_iter().flat_map(|e| {
        let again = button(p, Kind::Primary, t!("try-again")).on_press(|s: &mut State| s.start_capture());
        let settings = (recorder.permission == Some(Permission::Blocked))
            .then(|| button(p, Kind::Secondary, t!("open-settings")).on_press(|s: &mut State| s.recorder.open_settings()));
        [widgets::error(p, refusal(e)), buttons([again].into_iter().chain(settings))]
    });
    let driven = text("").font(theme::number_to(52.0, 700.0, 64.0)).color(p.fg).live_text_reflow(&ui.distance);
    let about = col().grow(1.0).min_w(0.0).gap(2.0).child(widgets::small(p, t!("driven-so-far")));
    let about = about.child(super::live::gps(p, &recorder.live, &recorder.live.status));
    let status = row().flex_wrap().items_center().gaps(4.0, GAP).child(driven).child(about.flex_basis(150.0));
    let traced = recorder.run.as_ref().is_some_and(|run| run.trace.len() >= 2);
    let actions = buttons([
        button(p, Kind::Secondary, t!("cancel")).press_if(!ui.stopping, |s: &mut State| s.push(Route::Import)),
        button(p, Kind::Stop, t!("stop")).press_if(traced && !ui.stopping, stop),
    ]);
    let hint = hint.map(|hint| widgets::body(p, hint));
    let options = Options { locate: false, ..Options::default() };
    let map = map::map(p, &ui.map, &View::default(), options, map, |_, _| {});
    let sheet = [status].into_iter().chain(hint).chain(refused).chain([actions]);
    over_sheet(p, crate::widgets::wide(cx), map, sheet).key("capture").on_mount(|s: &mut State, _| s.start_capture())
}

fn stop(s: &mut State) {
    s.capture.stopping = true;
    s.end_capture(|_, path| {
        // Tests and snapshots don't ask.
        let first = path.first().copied().filter(|_| !crate::tooling());
        let street = async move {
            match first {
                Some(first) => map::street_at(first).await,
                None => None,
            }
        };
        bg::run(street, |s, street| {
            if *s.route() == Route::RecordTrack && s.capture.stopping {
                editor::edit(s, Draft::imported(street.unwrap_or_else(|| t!("recorded-track")), path));
            }
        });
    });
}

/// Half way round the first preset.
fn traced(s: &mut State) {
    s.show(Route::RecordTrack);
    let track = s.saved_tracks[0].clone();
    let path = &track.waypoints[..20];
    let mut run = Run::still(recorder::Kind::Capture, None);
    let me = path[19];
    run.fix = Some(GPSFix { latitude: me.y(), longitude: me.x(), ..Default::default() });
    (run.trace, run.speed.distance_m) = (path.into(), 428.0);
    s.recorder.run = Some(run);
}

/// Refused for `e`. Being `starting` keeps it from asking again.
fn refused(s: &mut State, e: GpsError, permission: Permission) {
    s.show(Route::RecordTrack);
    (s.recorder.starting, s.recorder.refused, s.recorder.permission) = (true, Some(e), Some(permission));
}

pub const SCENES: &[Scene] = &[
    ("capture", traced),
    ("capture-starting", |s| {
        s.show(Route::RecordTrack);
        s.recorder.starting = true;
    }),
    ("capture-finishing", |s| {
        traced(s);
        s.capture.stopping = true;
    }),
    ("capture-refused", |s| refused(s, GpsError::LocationDisabled, Permission::Granted)),
    ("capture-blocked", |s| refused(s, GpsError::PermissionDenied, Permission::Blocked)),
];

#[cfg(test)]
mod tests {
    use rune::{Key, Runtime};

    use super::*;
    use crate::test;

    fn frame(rt: &mut Runtime<State>) {
        (0..3).for_each(|_| _ = rt.frame(1.0 / 60.0));
    }

    fn says(rt: &Runtime<State>, words: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_deref() == Some(words))
    }

    #[test]
    fn a_drive_opens_in_the_editor() {
        let mut rt = test::app();
        rt.state.show(Route::Import);
        frame(&mut rt);
        rt.click_by_role("button", "Record a track");
        frame(&mut rt);
        test::until(&mut rt, |s| s.capture.path.len() >= 2 && s.capture.me.is_some());
        let was = rt.state.capture.me;
        test::until(&mut rt, |s| s.capture.me != was);
        frame(&mut rt);
        rt.click_by_role("button", "Stop");
        test::until(&mut rt, |s| *s.route() == Route::NewTrack);
        frame(&mut rt);
        assert!(rt.state.recorder.run.is_none());
        assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("point-1")) && says(&rt, "Discard"));
        rt.key(Key::Escape.into());
        frame(&mut rt);
        assert_eq!(*rt.state.route(), Route::Import);
    }

    #[test]
    fn turning_the_phone_goes_on_with_the_same_drive() {
        let mut rt = test::app();
        rt.state.show(Route::RecordTrack);
        test::until(&mut rt, |s| s.recorder.run.is_some() && !s.recorder.starting);
        let clock = |rt: &Runtime<State>| rt.state.recorder.run.as_ref().unwrap().trace.len();
        test::until(&mut rt, |s| s.recorder.run.as_ref().unwrap().trace.len() >= 2);
        for size in [(915.0, 412.0), (412.0, 915.0)] {
            let was = clock(&rt);
            rt.set_viewport(size, 1.0);
            frame(&mut rt);
            assert!(!rt.state.recorder.starting && clock(&rt) >= was, "{size:?}");
        }
    }

    #[test]
    fn leaving_drops_the_drive_and_coming_back_starts_another() {
        let mut rt = test::app();
        rt.state.show(Route::RecordTrack);
        test::until(&mut rt, |s| s.recorder.run.is_some());
        rt.click_by_role("button", "Cancel");
        frame(&mut rt);
        assert!(*rt.state.route() == Route::Import && !rt.state.recorder.busy());
        rt.key(Key::Escape.into());
        test::until(&mut rt, |s| s.recorder.run.is_some());
    }

    #[test]
    fn a_refused_start_can_be_tried_again() {
        let mut rt = test::app();
        refused(&mut rt.state, GpsError::PermissionDenied, Permission::Blocked);
        frame(&mut rt);
        assert!(says(&rt, "Open settings"));
        rt.state.recorder.starting = false;
        rt.click_by_role("button", "Try again");
        test::until(&mut rt, |s| s.recorder.run.is_some());
    }

    /// In the same frame: there may be no other until the next fix.
    #[test]
    fn the_map_has_each_fix_at_once() {
        let mut rt = test::app();
        rt.state.show(Route::RecordTrack);
        test::until(&mut rt, |s| s.recorder.run.as_ref().is_some_and(|r| r.fix.is_some()));
        for _ in 0..100 {
            rt.frame(1.0 / 60.0);
            let run = rt.state.recorder.run.as_ref().unwrap();
            assert!(rt.state.capture.me == run.fix && Arc::ptr_eq(&rt.state.capture.path, &run.trace));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
