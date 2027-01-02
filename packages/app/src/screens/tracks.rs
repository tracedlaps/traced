//! The Tracks tab: pick one, Start, edit or share it.

use std::sync::Arc;

use rune::{Cx, El, Tx, col, el, row, text};
use traced_core::{gps::GpsError, timing::best_lap, track::Track};
use uuid::Uuid;

use super::speed::start_panel;
use crate::{
    platform::Permission,
    scenes::Scene,
    state::{Route, State},
    theme::{self, CLEAR, Palette, RADIUS, SMALL_GAP, theme},
    track_view::{thumb, track_view},
    tracks::PRESETS,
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
    let add = widgets::icon_button(p, icons::PLUS, t!("add-track")).on_press(|s: &mut State| s.push(Route::Import));
    let title = |add| row().items_center().justify_between().child(widgets::h1(p, t!("tracks"))).children(add);
    let Some(track) = s.saved_tracks.get(s.tracks.selected) else {
        let add = widgets::button(p, Kind::Primary, t!("add-track")).px(24.0).on_press(|s: &mut State| s.push(Route::Import));
        let empty = widgets::empty(p, icons::FLAG, t!("no-tracks"), t!("no-tracks-body"), add);
        return widgets::page().child(title(None)).child(empty);
    };
    let wide = widgets::wide(cx);
    // The one picked opens in its place, or beside the list.
    let tracks = s.saved_tracks.iter().enumerate().map(|(i, track)| {
        let picked = i == s.tracks.selected;
        if picked && !wide {
            return selected(s, p, track, cx);
        }
        let about = widgets::small(p, s.units.track(track));
        let best = best(s, track).map_or_else(el, |best| text(best).font(theme::number(22.0, 600.0)).color(p.fg));
        let row = widgets::item(p, thumb(p, track), &track.name, vec![about], best);
        let row = if wide { row.px(10.0).radius(RADIUS).fill(if picked { p.card } else { CLEAR }).checked(picked) } else { row };
        let key = track.uuid.to_string();
        let row = if picked { row.on_mount(seen(key.clone())) } else { row };
        row.key(key).on_press(move |s: &mut State| s.tracks.selected = i)
    });
    let [gps, start] = start_panel(s, p, Some(track.clone()));
    if wide {
        let list = widgets::scroll().key("tracks").child(col().children(tracks));
        // Another's starts from its top.
        let about = widgets::scroll().key(format!("about-{}", track.uuid)).gap(10.0).children(beside(s, p, track, cx)).child(gps);
        let list = col().gap(SMALL_GAP).child(title(Some(add))).child(list);
        return widgets::sides(0.95, list, col().gap(10.0).child(about).child(start));
    }
    // All but the GPS and Start scrolls; the GPS too with hardly any room, enlarged.
    let short = cx.window_height() < 32.0 * theme::body().size;
    let (inside, below) = if short { (Some(gps), None) } else { (None, Some(gps)) };
    let content = widgets::scroll().key("tracks").scroll_margin(SMALL_GAP).child(col().children(tracks)).children(inside);
    widgets::page().child(title(Some(add))).child(content).children(below).child(start)
}

fn best(s: &State, track: &Track) -> Option<String> {
    best_lap(&s.recordings, track.uuid).map(|(_, best)| lap_time(best.duration().as_seconds_f64()))
}

/// The track Start is for, set off from the others, and what else can be done with it.
fn selected(s: &State, p: &'static Palette, track: &Arc<Track>, cx: &Cx<State>) -> El {
    let key = format!("picked-{}", track.uuid);
    // All of it in view, wherever it opened.
    let card = widgets::card(p, true).key(key.clone()).on_mount(seen(key)).gap(10.0).mb(SMALL_GAP);
    let title = row().gap(12.0).items_start().child(words(s, p, track)).children(pb(s, p, track));
    let go =
        others(track).map(|(d, label, to)| widgets::button_with(p, Kind::Secondary, d, label).on_press(move |s: &mut State| s.push(to)));
    card.child(title).child(map(p, track, (0.22 * cx.window_height()).max(120.0))).child(widgets::equal_row(go))
}

/// The same beside the list, on a phone on its side.
fn beside(s: &State, p: &'static Palette, track: &Arc<Track>, cx: &Cx<State>) -> [El; 2] {
    let go = others(track).map(|(d, label, to)| widgets::icon_button(p, d, label).on_press(move |s: &mut State| s.push(to)));
    let map = map(p, track, (0.32 * cx.window_height()).min(320.0)).grow(1.0).flex_basis(0.0);
    [row().items_start().child(words(s, p, track)).children(go), row().items_center().gap(12.0).child(map).children(pb(s, p, track))]
}

fn others(track: &Track) -> [(&'static str, String, Route); 2] {
    [(icons::PENCIL, t!("edit-track"), Route::EditTrack(track.uuid)), (icons::SHARE, t!("share"), Route::ShareTrack(track.uuid))]
}

/// Scrolls to `key` once it's shown.
fn seen(key: String) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |_, tx| {
        tx.live_only();
        tx.scroll_into_view(key.clone());
    }
}

fn words(s: &State, p: &Palette, track: &Track) -> El {
    let tags =
        (!track.tags.is_empty()).then(|| row().flex_wrap().gap(4.0).mt(4.0).children(track.tags.iter().map(|tag| widgets::tag(p, tag))));
    let words = col().grow(1.0).min_w(0.0).gap(2.0).child(widgets::h2(p, &track.name)).child(widgets::small(p, s.units.track(track)));
    words.children(tags)
}

fn pb(s: &State, p: &Palette, track: &Track) -> Option<El> {
    best(s, track).map(|best| {
        let pb = text(t!("pb")).font(theme::text_style(13.0, 600.0)).color(p.accent_ink);
        col().items_end().child(pb).child(text(best).font(theme::number(30.0, 700.0)).color(p.fg))
    })
}

fn map(p: &'static Palette, track: &Arc<Track>, height: f32) -> El {
    track_view(p, track, Vec::new(), |shape, _| shape).w_full().h(height)
}

/// More than fit.
fn many() -> Vec<Arc<Track>> {
    let copy = |i: usize| {
        let mut track = PRESETS[i % 2].track.clone().build().expect("a preset builds");
        (track.uuid, track.name) = (Uuid::from_u128(i as u128 + 1), format!("Track {}", i + 1));
        Arc::new(track)
    };
    (0..12).map(copy).collect()
}

pub const SCENES: &[Scene] = &[
    ("tracks", |s| s.show(Route::Tracks)),
    ("tracks-many", |s| {
        s.show(Route::Tracks);
        s.saved_tracks = many();
        s.tracks.selected = 7;
    }),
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
    use rune::Runtime;

    use super::*;
    use crate::test;

    #[test]
    fn a_track_shows_its_best_lap() {
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        let track = rt.state.saved_tracks[0].clone();
        test::saved_drive(&mut rt.state, &track, 130);
        rt.frame(0.0);
        assert!(["856 m · 3 sectors", "PB", "0:4"].iter().all(|s| test::says(&rt, s)));
    }

    #[test]
    fn a_track_opens_in_its_place_all_in_view() {
        for size in [(412.0, 915.0), (360.0, 640.0)] {
            let mut rt = test::app_at(size, true);
            SCENES[1].1(&mut rt.state);
            let mut t = 0.0;
            let mut settle = |rt: &mut Runtime<State>| {
                (0..90).for_each(|_| {
                    t += 1.0 / 60.0;
                    rt.frame(t);
                })
            };
            let shown = |rt: &Runtime<State>, n: usize| {
                let all = rt.elements();
                let rect = |key: &str| all.iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
                let ([_, y, _, h], [_, top, _, height]) = (rect(&format!("picked-{}", Uuid::from_u128(n as u128))), rect("tracks"));
                assert!(y >= top - 0.5 && y + h <= top + height + 0.5, "{size:?} track {n}: {y}+{h} in {top}+{height}");
                let names: Vec<_> = all.iter().filter_map(|e| e.text.as_ref()?.strip_prefix("Track ")?.parse::<usize>().ok()).collect();
                assert!(names.is_sorted(), "{names:?}");
            };
            settle(&mut rt);
            shown(&rt, 8);
            // Below the one open, then above it, each scrolled to first.
            for (n, wheel) in [(12, -5000.0), (1, 5000.0), (3, -150.0), (6, -200.0)] {
                rt.wheel(200.0, size.1 / 2.0, wheel);
                settle(&mut rt);
                rt.click_by_role("button", &format!("Track {n}"));
                settle(&mut rt);
                assert_eq!(rt.state.tracks.selected, n - 1);
                shown(&rt, n);
            }
        }
    }

    #[test]
    fn on_its_side_the_track_picked_is_beside_the_list_with_start() {
        let mut rt = test::app_at((752.0, 320.0), true);
        SCENES[1].1(&mut rt.state);
        (0..60).for_each(|i| _ = rt.frame(f64::from(i) / 60.0));
        let place = |rt: &Runtime<State>, label: &str| rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)).unwrap().rect;
        // The list is scrolled to it.
        assert!((0.0..320.0).contains(&place(&rt, "Track 8")[1]));
        rt.click_by_role("button", "Track 7");
        rt.frame(2.0);
        assert_eq!(rt.state.tracks.selected, 6);
        for label in ["Start", "Edit track", "Share"] {
            let [x, y, _, h] = place(&rt, label);
            assert!(x > 376.0 && y >= 0.0 && y + h <= 320.0, "{label}");
        }
    }

    #[test]
    fn the_track_picked_is_edited_shared_and_driven() {
        fn pick(rt: &mut Runtime<State>, name: &str) {
            if rt.elements().iter().any(|e| e.role == "button" && e.label.as_deref() == Some(name)) {
                rt.click_by_role("button", name);
            }
        }
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        let track = rt.state.saved_tracks[1].clone();
        for (press, to) in [("Edit track", Route::EditTrack(track.uuid)), ("Share", Route::ShareTrack(track.uuid))] {
            rt.frame(0.0);
            pick(&mut rt, &track.name);
            rt.frame(0.1);
            rt.click_by_role("button", press);
            assert_eq!(*rt.state.route(), to);
            rt.state.back();
        }
        rt.invalidate();
        rt.frame(0.2);
        pick(&mut rt, &track.name);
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
