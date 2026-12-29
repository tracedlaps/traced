//! A saved recording: replay, delete, its report, and in debug builds the track it's timed on.

use rune::{Cx, El, col, row};
use tokio::task::spawn_blocking;
use traced_core::{store::SavedRecording, track::Session};
use uuid::Uuid;

use super::{
    history::{name, when},
    report::{self, Fixes, day, drive, record, track_of},
};
use crate::{
    bg,
    map::{self, Map, Options},
    scenes::Scene,
    state::{Route, State},
    storage::Storage,
    theme::{DISABLED, Palette, RADIUS, theme},
    widgets::{self, Kind, Press, body, button, small},
};

#[derive(Default)]
pub struct Ui {
    /// Replay all of it, not only the timed part.
    whole: bool,
    confirm: bool,
    /// The track list is open.
    picking: bool,
    error: Option<String>,
    map: Map,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let id = match *s.route() {
        Route::SavedResults(id) => id,
        _ => Uuid::nil(),
    };
    let Some(r) = s.recordings.iter().find(|r| r.id == id) else {
        return widgets::page().child(widgets::note(p, t!("recording-not-found")));
    };
    let ui = &s.saved_results;
    let timed = r.session.as_ref().and_then(Session::timed);
    let replayed = s.recorder.replaying() == Some(id);
    let (track, whole) = (track_of(&s.saved_tracks, r.session.as_ref()).cloned(), ui.whole);
    let replay = button(p, Kind::Primary, t!("replay"))
        .press_if(!s.recorder.busy(), move |s: &mut State| s.replay(id, track.clone(), timed.filter(|_| !whole)));
    let trim = timed
        .map(|_| widgets::checkbox(p, t!("replay-trim"), !whole).on_press(|s: &mut State| s.saved_results.whole = !s.saved_results.whole));
    // Without a track, where it went; a track's map comes with its braking zones.
    let path = s.report.data.as_ref().filter(|d| r.session.is_none() && !d.map.trace.is_empty()).map(|d| {
        let options = Options { locate: false, search: false };
        let shown = map::map(&ui.map, &d.map, options, |s| &mut s.saved_results.map, |_, _| {});
        col().key("path").h(cx.window_height() * 0.45).radius(RADIUS).clip_rounded(RADIUS).child(shown)
    });
    let report = report::view(s, cx, Fixes::Saved(id), r.speedometer, r.session.as_ref(), r.g.as_ref());

    let remove = widgets::section(p).key("remove").children(ui.error.clone().map(|e| widgets::error(p, e)));
    let remove = match ui.confirm {
        true => remove
            .child(widgets::error(p, t!("delete-recording-warning")))
            .child(button(p, Kind::Stop, t!("delete-recording")).on_press(move |s: &mut State| delete(s, id)))
            .child(button(p, Kind::Secondary, t!("keep-recording")).on_press(|s: &mut State| s.saved_results.confirm = false)),
        // Not while it's being replayed.
        false => remove
            .child(button(p, Kind::Secondary, t!("delete-recording")).press_if(!replayed, |s: &mut State| s.saved_results.confirm = true)),
    };

    widgets::page()
        .child(widgets::h1(p, name(&s.saved_tracks, r.session.as_ref())))
        .child(small(p, when(r.started_at)))
        // Dev builds only: re-times a test recording made on the wrong track.
        .children(cfg!(debug_assertions).then(|| picker(s, p, r, replayed)))
        .children(r.interrupted.then(|| small(p, t!("interrupted-detail")).color(p.accent)))
        .child(replay)
        .children(trim)
        .child(widgets::scroll().children(path).child(report).child(remove))
}

fn picker(s: &State, p: &Palette, r: &SavedRecording, replayed: bool) -> El {
    let id = r.id;
    let none = r.session.is_none().then(|| "—".to_string());
    let skip = usize::from(none.is_some());
    let selected = r.session.as_ref().and_then(|x| s.saved_tracks.iter().position(|t| t.uuid == x.track_id)).unwrap_or(0);
    let options: Vec<_> = none.into_iter().chain(s.saved_tracks.iter().map(|t| t.name.clone())).collect();
    let current = r.session.as_ref().map(|x| x.track_id);
    let select = widgets::select(p, &options, selected, s.saved_results.picking, move |s: &mut State, pick| {
        s.saved_results.picking = pick.is_none() && !s.saved_results.picking && !replayed;
        let picked = pick.and_then(|i| s.saved_tracks.get(i.checked_sub(skip)?));
        let Some(track) = picked.filter(|t| Some(t.uuid) != current).cloned() else { return };
        change(
            s,
            id,
            move |db| db.set_recording_track(id, &track),
            t!("change-track-failed"),
            |s| {
                (s.report, s.lap_chart) = Default::default();
            },
        );
    });
    let label = body(p, t!("recording-track")).color(p.muted).py(9.0);
    row().gap(12.0).opacity(if replayed { DISABLED } else { 1.0 }).child(label).child(select.grow(1.0))
}

fn delete(s: &mut State, id: Uuid) {
    change(
        s,
        id,
        move |db| db.delete_recording(id),
        t!("delete-recording-failed"),
        |s| {
            s.back();
            if *s.route() != Route::History {
                s.push(Route::History);
            }
        },
    );
}

/// Changes the store off the UI thread and shows what's in it after; `failed` says it couldn't.
/// `then` and the failure only reach recording `id`'s screen if it's still up.
fn change(s: &mut State, id: Uuid, change: impl FnOnce(&Storage) -> Option<()> + Send + 'static, failed: String, then: fn(&mut State)) {
    let storage = s.storage.clone();
    let work = move || change(&storage).map(|()| storage.recordings());
    bg::run(async move { spawn_blocking(work).await.ok().flatten() }, move |s, left| {
        let up = *s.route() == Route::SavedResults(id);
        match left {
            Some(left) => {
                s.recordings = left;
                if up {
                    then(s);
                }
            }
            None if up => s.saved_results.error = Some(failed),
            None => {}
        }
    });
}

/// The older of two sessions, so its best lap is compared with the PB.
fn older(s: &mut State) {
    let (id, _) = report::sessions(s);
    report::show(s, Route::SavedResults(id));
}

pub const SCENES: &[Scene] = &[
    ("saved_results", older),
    ("saved_results-delete", |s| {
        older(s);
        s.saved_results.confirm = true;
    }),
    ("saved_results-run", |s| {
        let descent = s.saved_tracks[1].clone();
        let (id, _) = record(&s.storage, Some(&descent), drive(&descent, day(0), &[1.0]));
        report::show(s, Route::SavedResults(id));
    }),
    ("saved_results-untimed", |s| {
        let karting = s.saved_tracks[0].clone();
        let (id, _) = record(&s.storage, None, drive(&karting, day(0), &[0.6]));
        report::show(s, Route::SavedResults(id));
        s.recordings[0].interrupted = true;
        s.recordings[0].g = None;
    }),
    ("saved_results-no-laps", |s| {
        let karting = s.saved_tracks[0].clone();
        let (id, _) = record(&s.storage, Some(&karting), drive(&karting, day(0), &[0.8]).into_iter().take(20).collect());
        report::show(s, Route::SavedResults(id));
    }),
    ("saved_results-missing", |s| s.show(Route::SavedResults(Uuid::nil()))),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{screens::report::tests::opened, test};

    #[test]
    fn deleting_asks_first_and_goes_back_to_history() {
        let (mut rt, id) = opened(4000.0);
        test::until(&mut rt, |s| s.report.data.is_some());
        rt.click_by_role("button", "Delete recording");
        rt.click_by_role("button", "Keep recording");
        assert!(!rt.state.saved_results.confirm);
        rt.click_by_role("button", "Delete recording");
        rt.click_by_role("button", "Delete recording");
        test::until(&mut rt, |s| *s.route() == Route::History);
        assert!(rt.state.recordings.len() == 1 && rt.state.storage.fixes(id).is_empty());
        assert!(!rt.state.back(), "not on top of the History it came from");
    }

    #[test]
    fn replays_and_cant_be_deleted_meanwhile() {
        let (mut rt, id) = opened(4000.0);
        rt.frame(0.0);
        rt.click_by_role("checkbox", "Skip before the start and after the finish");
        assert!(rt.state.saved_results.whole);
        rt.click_by_role("button", "Replay");
        test::until(&mut rt, |s| *s.route() == Route::Live);
        assert_eq!(rt.state.recorder.replaying(), Some(id));
        rt.update(|s, _| _ = s.back());
        rt.frame(100.0);
        for label in ["Replay", "Delete recording"] {
            assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some(label) && e.disabled), "{label}");
        }
        rt.state.stop();
        assert_eq!(*rt.state.route(), Route::SavedResults(id));
    }

    #[test]
    fn a_debug_build_times_it_on_another_track() {
        let (mut rt, id) = opened(4000.0);
        test::until(&mut rt, |s| s.report.data.is_some());
        let descent = rt.state.saved_tracks[1].clone();
        rt.click_by_role("button", "Mondercange ACL Karting");
        rt.click_by_role("button", &descent.name);
        let track = move |s: &State| s.recordings.iter().find(|r| r.id == id).and_then(|r| r.session.as_ref()).map(|x| x.track_id);
        test::until(&mut rt, |s| track(s) == Some(descent.uuid));
        test::until(&mut rt, |s| s.report.data.is_some());
        assert!(rt.state.saved_results.error.is_none() && !rt.state.saved_results.picking);
    }
}
