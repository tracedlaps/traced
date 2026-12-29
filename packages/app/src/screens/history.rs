//! The History tab: saved recordings, newest first, only the visible ones built.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use rune::{Cx, El, GrowthSpec, col};
use traced_core::{
    store::SavedRecording,
    timing::best_lap,
    track::{Completed, Lap, Session, Track},
};

use super::report::{self, day, drive, record, track_of};
use crate::{
    i18n::local_date,
    scenes::Scene,
    state::{Route, State},
    theme::{Palette, SMALL_GAP, theme},
    units::lap_time,
    widgets::{self, Kind, body, button, card, icons, small},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let page = widgets::page().child(widgets::h1(p, t!("history")));
    if s.recordings.is_empty() {
        let choose = button(p, Kind::Primary, t!("choose-track")).px(24.0).py(14.0).on_press(|s: &mut State| s.push(Route::Tracks));
        return page.child(widgets::empty(p, icons::HISTORY, t!("no-recordings"), t!("no-recordings-body")).child(choose));
    }
    let rows = col().w_full().gap(SMALL_GAP).growth(GrowthSpec::default()).virtual_rows(
        s.recordings.len(),
        92.0,
        |s: &State, i| s.recordings[i].id.to_string().into(),
        move |s, i| item(s, p, &s.recordings[i]),
    );
    page.child(widgets::scroll().child(rows))
}

fn item(s: &State, p: &Palette, r: &SavedRecording) -> El {
    let id = r.id;
    let title = name(&s.saved_tracks, r.session.as_ref());
    let timed = format!("{} · {}", when(r.started_at), outcome(&s.recordings, r.session.as_ref()));
    let (distance, top) = (s.units.distance(r.speedometer.distance_m), s.units.speed(r.speedometer.top_speed_ms));
    let driven = format!("{distance} · {} {top}", t!("stat-top"));
    card(p, false)
        .role("button")
        .label(format!("{title}, {timed}, {driven}"))
        .press_scale(0.98)
        .focus_ring(2.0, 0.0, p.fg)
        .on_press(move |s: &mut State| s.push(Route::SavedResults(id)))
        .child(body(p, title))
        .child(small(p, timed))
        .child(small(p, driven))
        .children(r.interrupted.then(|| small(p, t!("interrupted")).color(p.accent)))
}

/// The recording's track.
pub fn name(tracks: &[Arc<Track>], session: Option<&Session>) -> String {
    track_of(tracks, session).map_or_else(|| t!("no-track"), |t| t.name.clone())
}

pub fn when(at: DateTime<Utc>) -> String {
    local_date(at, "%a %-d %b, %H:%M")
}

/// Laps and the best, the run's time, or why there's neither; PB if it holds the track's.
fn outcome(recordings: &[SavedRecording], session: Option<&Session>) -> String {
    let Some(session) = session else {
        return t!("speedometer-only");
    };
    let Some(best) = session.laps().iter().map(Lap::duration).min() else {
        return t!("no-completed-laps");
    };
    let pb = best_lap(recordings, session.track_id).is_some_and(|(_, pb)| session.laps().contains(pb));
    let best = lap_time(best.as_seconds_f64());
    let pb = if pb { format!(" · {}", t!("pb")) } else { String::new() };
    match &session.completed {
        Completed::Laps(laps) => t!("outcome-laps", count: laps.len(), best: best) + &pb,
        Completed::Run(_) => t!("outcome-run", best: best) + &pb,
    }
}

/// Every kind of row, more of them than fit.
fn full(s: &mut State) {
    let (karting, descent) = (s.saved_tracks[0].clone(), s.saved_tracks[1].clone());
    report::sessions(s);
    record(&s.storage, Some(&descent), drive(&descent, day(4), &[1.0]));
    record(&s.storage, None, drive(&karting, day(5), &[0.6]));
    record(&s.storage, Some(&karting), drive(&karting, day(6), &[0.8]).into_iter().take(20).collect());
    for i in 7..10 {
        record(&s.storage, Some(&karting), drive(&karting, day(i), &[0.85]));
    }
    s.recordings = s.storage.recordings();
    s.recordings[1].interrupted = true;
    s.show(Route::History);
}

pub const SCENES: &[Scene] = &[("history", full), ("history-empty", |s| s.show(Route::History))];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test;

    #[test]
    fn only_the_rows_in_sight_are_built_and_a_tap_opens_one() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        rt.frame(0.0);
        rt.click_by_role("button", "Choose a track");
        assert_eq!(*rt.state.route(), Route::Tracks);

        let karting = rt.state.saved_tracks[0].clone();
        for i in 0..60 {
            record(&rt.state.storage, None, drive(&karting, day(i), &[1.0]).into_iter().take(3).collect());
        }
        rt.update(|s, _| {
            s.recordings = s.storage.recordings();
            s.show(Route::History);
        });
        rt.frame(1.0);
        let rows: Vec<_> = rt.elements().into_iter().filter_map(|e| e.label.filter(|l| l.starts_with("No track, "))).collect();
        assert!((5..30).contains(&rows.len()), "{} of 60 built", rows.len());
        rt.click_by_role("button", &rows[1]);
        assert_eq!(*rt.state.route(), Route::SavedResults(rt.state.recordings[1].id));
    }

    #[test]
    fn a_row_says_how_it_went() {
        let mut rt = test::app();
        full(&mut rt.state);
        let s = &rt.state;
        let said: Vec<_> = s.recordings.iter().map(|r| outcome(&s.recordings, r.session.as_ref())).collect();
        for expected in ["No completed laps", "Speedometer only", "3 laps · best 0:53.6 · PB", "Run "] {
            assert!(said.iter().any(|o| o.starts_with(expected)), "{expected}: {said:?}");
        }
    }
}
