//! The Tracks tab: pick one, Start, edit or share it.

use std::sync::Arc;

use rune::{Cx, El, ScrollSpec, col, row};
use traced_core::{gps::GpsError, timing::best_lap, track::Track};

use super::speed::start_panel;
use crate::{
    platform::Permission,
    scenes::Scene,
    state::{Route, State},
    theme::{self, BORDER, Palette, SMALL_GAP, theme},
    track_view::thumb,
    units::lap_time,
    widgets::{self, Kind, icons},
};

#[derive(Default)]
pub struct Ui {
    /// Its place in `State::saved_tracks`.
    selected: usize,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let page = widgets::page().child(widgets::h1(p, t!("tracks")));
    let Some(track) = s.saved_tracks.get(s.tracks.selected) else {
        let add = widgets::button(p, Kind::Primary, t!("add-track")).px(24.0).on_press(|s: &mut State| s.push(Route::Import));
        return page.child(widgets::empty(p, icons::FLAG, t!("no-tracks"), t!("no-tracks-body"), add));
    };
    let cards = s.saved_tracks.iter().enumerate().map(|(i, track)| {
        let selected = i == s.tracks.selected;
        card(s, p, track, selected).on_press(move |s: &mut State| s.tracks.selected = i)
    });
    let go = |label, to| widgets::button(p, Kind::Secondary, label).on_press(move |s: &mut State| s.push(to));
    let [gps, start] = start_panel(s, p, Some(track.clone()));
    // The list scrolls in the height left. With hardly any, enlarged, all but Start and why it didn't scrolls as one.
    let list = col().grow(1.0).gap(SMALL_GAP).children(cards);
    let short = cx.window_height() < 32.0 * theme::body().size;
    let content = widgets::scroll()
        .child(if short { list } else { list.min_h(0.0).scroll(ScrollSpec::default()) })
        .child(widgets::equal_row([go(t!("edit-track"), Route::EditTrack(track.uuid)), go(t!("share"), Route::ShareTrack(track.uuid))]))
        .child(gps);
    page.child(content).child(start)
}

fn card(s: &State, p: &'static Palette, track: &Arc<Track>, selected: bool) -> El {
    // What's timed: start to finish, or a lap.
    let length: f64 = track.sectors().map(|sector| sector.length).sum();
    let mut about = format!("{} · {}", s.units.length(length), t!("sector-count", count: track.sectors().count()));
    if let Some((_, best)) = best_lap(&s.recordings, track.uuid) {
        about += &format!(" · {} {}", t!("pb"), lap_time(best.duration().as_seconds_f64()));
    }
    let tags =
        (!track.tags.is_empty()).then(|| row().flex_wrap().gap(4.0).mt(6.0).children(track.tags.iter().map(|tag| widgets::tag(p, tag))));
    let words = col().grow(1.0).min_w(0.0).child(widgets::body(p, &track.name)).child(widgets::small(p, about)).children(tags);
    widgets::card(p, selected)
        .role("button")
        .label(track.name.clone())
        .a11y_selected(selected)
        .focus_ring(BORDER, -BORDER, p.fg)
        .child(row().gap(12.0).items_center().child(words).child(thumb(p, track)))
}

pub const SCENES: &[Scene] = &[
    ("tracks", |s| s.show(Route::Tracks)),
    ("tracks-empty", |s| {
        s.show(Route::Tracks);
        s.saved_tracks.clear();
    }),
    ("tracks-refused", |s| {
        s.show(Route::Tracks);
        (s.recorder.permission, s.recorder.refused) = (Some(Permission::Blocked), Some(GpsError::PermissionDenied));
    }),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test;

    #[test]
    fn a_track_shows_its_best_lap() {
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        let track = rt.state.saved_tracks[0].clone();
        test::saved_drive(&mut rt.state, &track, 130);
        rt.frame(0.0);
        let about = "856 m · 3 sectors · PB 0:4";
        assert!(rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.starts_with(about))));
    }

    #[test]
    fn the_track_picked_is_edited_shared_and_driven() {
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        let track = rt.state.saved_tracks[1].clone();
        for (press, to) in [("Edit track", Route::EditTrack(track.uuid)), ("Share", Route::ShareTrack(track.uuid))] {
            rt.frame(0.0);
            rt.click_by_role("button", &track.name);
            rt.frame(0.1);
            rt.click_by_role("button", press);
            assert_eq!(*rt.state.route(), to);
            rt.state.back();
        }
        rt.invalidate();
        rt.frame(0.2);
        rt.click_by_role("button", &track.name);
        rt.frame(0.3);
        rt.click_by_role("button", "Start");
        test::until(&mut rt, |s| *s.route() == Route::Live);
        assert_eq!(rt.state.recorder.run.as_ref().unwrap().track.as_ref().unwrap().uuid, track.uuid);
        test::until(&mut rt, |s| s.recorder.run.as_ref().unwrap().fix.is_some());
        rt.click_by_role("button", "Stop");
        assert_eq!(*rt.state.route(), Route::Results);
        test::until(&mut rt, |s| s.recorder.last_summary.is_some());
        assert_eq!(rt.state.recordings[0].session.as_ref().unwrap().track_id, track.uuid);
    }
}
