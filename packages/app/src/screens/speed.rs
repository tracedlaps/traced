//! The Speed tab: the speedometer and Start.

use std::sync::Arc;

use rune::{Cx, El, col};
use traced_core::{gps::GpsError, track::Track};

use super::live;
use crate::{
    platform::Permission,
    recorder::refusal,
    scenes::Scene,
    state::{Route, State},
    theme::{self, GAP, MAX_W, PAD_X, Palette, theme},
    widgets::{self, Kind, Press},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let [gps, start] = start_panel(s, p, None);
    let title = widgets::h1(p, t!("speedometer"));
    if widgets::wide(cx) {
        let width = (0.42 * cx.window_width()).min(0.92 * cx.window_height());
        let about = widgets::scroll().child(title).child(widgets::body(p, t!("speedometer-about")).color(p.muted).grow(1.0)).child(gps);
        let gauge = col().center().child(widgets::gauge(p, None, s.units, width));
        return widgets::sides(1.1, gauge, col().gap(GAP).child(about).child(start));
    }
    let width = (cx.window_width().min(MAX_W) - 2.0 * PAD_X).min(0.5 * cx.window_height());
    let idle = col()
        .grow(1.0)
        .items_center()
        .justify_center()
        .gap(20.0)
        .child(widgets::gauge(p, None, s.units, width))
        .child(widgets::note(p, t!("speedometer-about")));
    widgets::page().child(title).child(widgets::scroll().child(idle).child(gps)).child(start)
}

/// The GPS and its permission, why the last start didn't, and Start: timed on `track`, or for the speed alone.
pub fn start_panel(s: &State, p: &Palette, track: Option<Arc<Track>>) -> [El; 2] {
    let r = &s.recorder;
    let permission = r.permission.and_then(|permission| match permission {
        Permission::Denied => Some(t!("permission-ask")),
        Permission::Granted => None,
        Permission::Blocked => Some(t!("permission-blocked")),
    });
    let settings = (r.permission == Some(Permission::Blocked)).then(|| {
        let button = widgets::button(p, Kind::Primary, t!("open-settings"));
        button.mt(theme::SMALL_GAP).on_press(|s: &mut State| s.recorder.open_settings())
    });
    let gps =
        col().child(live::gps(p, &r.live, &r.live.status)).children(permission.map(|about| widgets::small(p, about))).children(settings);
    let start = widgets::button(p, Kind::Primary, t!("start")).min_h(60.0).press_if(!r.busy(), move |s: &mut State| s.start(track.clone()));
    // Beside what was pressed, so it's seen however little fits.
    let refused = r.refused.as_ref().map(|e| widgets::error(p, refusal(e)));
    [gps, col().gap(theme::SMALL_GAP).children(refused).child(start)]
}

pub const SCENES: &[Scene] = &[
    ("speed", |s| s.show(Route::Speed)),
    ("speed-blocked", |s| {
        s.show(Route::Speed);
        s.recorder.permission = Some(Permission::Blocked);
        s.recorder.refused = Some(GpsError::PermissionDenied);
    }),
];

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use super::*;
    use crate::{
        recorder::Run,
        screens::tracks,
        test::{self, drag},
    };

    #[test]
    fn the_panel_says_what_stands_in_the_way() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        for (permission, says) in [
            (Permission::Denied, Some(t!("permission-ask"))),
            (Permission::Granted, None),
            (Permission::Blocked, Some(t!("permission-blocked"))),
        ] {
            rt.state.recorder.permission = Some(permission);
            rt.invalidate();
            rt.frame(0.0);
            let shown = rt.elements();
            for words in [t!("permission-ask"), t!("permission-blocked")] {
                let there = shown.iter().any(|e| e.text.as_ref() == Some(&words));
                assert_eq!(there, says.as_ref() == Some(&words), "{words}");
            }
            let settings = shown.iter().any(|e| e.label.as_deref() == Some("Open settings"));
            assert_eq!(settings, permission == Permission::Blocked);
        }
    }

    #[test]
    fn enlarged_the_rest_scrolls_above_start() {
        for (_, scene) in [SCENES[1], tracks::SCENES[3]] {
            let mut rt = test::app_at((360.0, 640.0), true);
            scene(&mut rt.state);
            rt.set_system_text_scale(2.0);
            rt.frame(0.0);
            let place = |rt: &Runtime<State>, label| rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)).unwrap().rect;
            let bottom = |[_, y, _, h]: [f32; 4]| y + h;
            let start = place(&rt, "Start");
            assert!(bottom(start) <= place(&rt, "Speed")[1] && start[1] > 0.0, "{start:?}");
            let there = (0..20).any(|_| {
                drag(&mut rt, [180.0, 180.0], [0.0, -60.0]);
                bottom(place(&rt, "Open settings")) <= start[1]
            });
            assert!(there, "{:?} {start:?}", place(&rt, "Open settings"));
        }
    }

    #[test]
    fn start_waits_for_what_runs() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        rt.state.recorder.run = Some(Run::still(crate::recorder::Kind::Recording, None));
        rt.frame(0.0);
        rt.click_by_role("button", "Start");
        assert!(!rt.state.recorder.starting);
        rt.state.recorder.run = None;
        rt.invalidate();
        rt.frame(0.1);
        rt.click_by_role("button", "Start");
        assert!(rt.state.recorder.starting);
    }
}
