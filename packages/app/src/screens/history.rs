//! The History tab: saved recordings, newest first, only the visible ones built.

use std::{ops::Range, rc::Rc, sync::Arc};

use chrono::{DateTime, Utc};
use rune::{Cx, El, GrowthSpec, col, el, row, text};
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
    theme::{self, Palette, SMALL_GAP, WIDE, theme},
    units::lap_time,
    widgets::{self, Kind, button, icons, small},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let wide = widgets::wide(cx);
    let page =
        if wide { widgets::page().max_w(WIDE).py(12.0).gap(SMALL_GAP) } else { widgets::page() }.child(widgets::h1(p, t!("history")));
    if s.recordings.is_empty() {
        let choose = button(p, Kind::Primary, t!("choose-track")).px(24.0).py(14.0).on_press(|s: &mut State| s.push(Route::Tracks));
        return page.child(widgets::empty(p, icons::HISTORY, t!("no-recordings"), t!("no-recordings-body"), choose));
    }
    // Two to a line where it's wide, each month from a new one.
    let mut lines: Vec<Range<usize>> = Vec::new();
    for i in 0..s.recordings.len() {
        match lines.last_mut() {
            Some(line) if wide && line.len() == 1 && !starts_month(s, i) => line.end += 1,
            _ => lines.push(i..i + 1),
        }
    }
    let lines: Rc<[_]> = lines.into();
    let ids = lines.clone();
    let rows = col().w_full().growth(GrowthSpec::default()).virtual_rows(
        lines.len(),
        72.0,
        move |s: &State, i| s.recordings[ids[i].start].id.to_string().into(),
        move |s, i| {
            let items = lines[i].clone().map(|i| item(s, p, i).grow(1.0).flex_basis(0.0).min_w(0.0));
            let gap = (wide && lines[i].len() == 1).then(|| el().grow(1.0).flex_basis(0.0));
            col().w_full().children(heading(s, p, lines[i].start)).child(row().gap(28.0).children(items).children(gap))
        },
    );
    page.child(widgets::scroll().child(rows))
}

fn starts_month(s: &State, i: usize) -> bool {
    let month = |r: &SavedRecording| local_date(r.started_at, "%Y-%m");
    i == 0 || month(&s.recordings[i - 1]) != month(&s.recordings[i])
}

/// The month of recording `i`, if it's the month's first.
fn heading(s: &State, p: &Palette, i: usize) -> Option<El> {
    let r = &s.recordings[i];
    starts_month(s, i).then(|| {
        let this_year = local_date(r.started_at, "%Y") == local_date(Utc::now(), "%Y");
        let name = local_date(r.started_at, if this_year { "%B" } else { "%B %Y" });
        text(name).font(theme::label()).color(p.muted).role("heading").pt(if i == 0 { 0.0 } else { 20.0 }).pb(SMALL_GAP)
    })
}

fn item(s: &State, p: &Palette, i: usize) -> El {
    let r = &s.recordings[i];
    let (id, session) = (r.id, r.session.as_ref());
    let title = name(&s.saved_tracks, session);
    let (outcome, best) = outcome(&s.recordings, session);
    let (distance, top) = (s.units.distance(r.speedometer.distance_m), s.units.speed(r.speedometer.top_speed_ms));
    let driven = format!("{outcome} · {distance} · {}", t!("top-speed", speed: top));
    let line = |style, color, s: String| text(s).font(style).color(color);
    let date = col()
        .w(44.0)
        .shrink_by(0.0)
        .items_center()
        .child(line(theme::number(26.0, 700.0), p.fg, local_date(r.started_at, "%-d")))
        .child(line(theme::text_style(13.0, 400.0), p.muted, local_date(r.started_at, "%a")));
    let last = match &best {
        Some((time, pb)) => col()
            .items_end()
            .gap(2.0)
            .child(line(theme::number(26.0, 600.0), p.fg, time.clone()))
            .children(pb.then(|| widgets::award(p, t!("pb")))),
        None => line(theme::number(26.0, 600.0), p.muted, "–".into()),
    };
    let about = [Some(small(p, driven.clone())), r.interrupted.then(|| small(p, t!("interrupted")).color(p.accent_ink))];
    let best = best.map_or_else(String::new, |(time, pb)| format!(", {time}{}", if pb { format!(" {}", t!("pb")) } else { String::new() }));
    widgets::item(p, date, &title, about.into_iter().flatten().collect(), last)
        .label(format!("{title}, {}, {driven}{best}", when(r.started_at)))
        .on_press(move |s: &mut State| s.push(Route::SavedResults(id)))
}

/// The recording's track.
pub fn name(tracks: &[Arc<Track>], session: Option<&Session>) -> String {
    track_of(tracks, session).map_or_else(|| t!("no-track"), |t| t.name.clone())
}

pub fn when(at: DateTime<Utc>) -> String {
    local_date(at, "%a %-d %b, %H:%M")
}

/// Laps, a run, or why there's neither; and the best time, and whether it's the track's.
fn outcome(recordings: &[SavedRecording], session: Option<&Session>) -> (String, Option<(String, bool)>) {
    let Some(session) = session else {
        return (t!("speedometer"), None);
    };
    let Some(best) = session.laps().iter().map(Lap::duration).min() else {
        return (t!("no-completed-laps"), None);
    };
    let pb = best_lap(recordings, session.track_id).is_some_and(|(_, pb)| session.laps().contains(pb));
    let how = match &session.completed {
        Completed::Laps(laps) => t!("lap-count", count: laps.len()),
        Completed::Run(_) => t!("run"),
    };
    (how, Some((lap_time(best.as_seconds_f64()), pb)))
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
    fn on_its_side_there_are_two_to_a_line_and_none_is_left_out() {
        let mut rt = test::app_at((800.0, 700.0), true);
        full(&mut rt.state);
        rt.frame(0.0);
        let rows: Vec<_> = rt.elements().into_iter().filter(|e| e.role == "button" && e.rect[2] > 200.0).map(|e| e.rect).collect();
        assert_eq!(rows.len(), rt.state.recordings.len());
        assert!(rows.iter().any(|r| r[0] > 400.0) && rows.iter().all(|r| r[2] < 400.0), "{rows:?}");
    }

    #[test]
    fn a_row_says_how_it_went() {
        let mut rt = test::app();
        full(&mut rt.state);
        let s = &rt.state;
        let said: Vec<_> = s.recordings.iter().map(|r| outcome(&s.recordings, r.session.as_ref())).collect();
        for (how, best) in [("No completed laps", None), ("Speedometer", None), ("3 laps", Some(("0:53.6", true)))] {
            let expected = (how.to_string(), best.map(|(time, pb): (&str, _)| (time.to_string(), pb)));
            assert!(said.contains(&expected), "{expected:?}: {said:?}");
        }
        assert!(said.iter().any(|(how, best)| how == "Run" && best.is_some()), "{said:?}");
    }
}
