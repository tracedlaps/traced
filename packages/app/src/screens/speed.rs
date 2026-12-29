//! The Speed tab: the speedometer and Start.

use std::sync::Arc;

use rune::{Cx, El, col, text};
use traced_core::{gps::GpsError, track::Track};

use crate::{
    platform::Permission,
    recorder::refusal,
    scenes::Scene,
    state::{Route, State},
    theme::{self, Palette, theme},
    widgets::{self, Kind, Press},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let idle = widgets::scroll()
        .gap(0.0)
        .items_center()
        .justify_center()
        .child(text("0").font(theme::speed()).color(p.muted))
        .child(widgets::small(p, t!("speedometer-idle", unit: s.units.speed_unit())));
    widgets::page().child(widgets::h1(p, t!("speedometer"))).child(idle).children(start_panel(s, p, None))
}

/// The GPS and its permission, why the last start didn't, and Start: timed on `track`, or for the speed alone.
pub fn start_panel(s: &State, p: &Palette, track: Option<Arc<Track>>) -> [El; 2] {
    let r = &s.recorder;
    let permission = r.permission.map(|permission| match permission {
        Permission::Denied => t!("permission-ask"),
        Permission::Granted => t!("permission-granted"),
        Permission::Blocked => t!("permission-blocked"),
    });
    let settings = (r.permission == Some(Permission::Blocked)).then(|| {
        let button = widgets::button(p, Kind::Primary, t!("open-settings"));
        button.mt(theme::SMALL_GAP).on_press(|s: &mut State| s.recorder.open_settings())
    });
    let gps = col()
        .child(widgets::body(p, "").live_text_reflow(&r.live.status))
        .children(permission.map(|about| widgets::small(p, about)))
        .children(settings)
        .children(r.refused.as_ref().map(|e| widgets::error(p, refusal(e)).mt(theme::SMALL_GAP)));
    let start = widgets::button(p, Kind::Primary, t!("start")).press_if(!r.busy(), move |s: &mut State| s.start(track.clone()));
    [gps, start]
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
    use super::*;
    use crate::{recorder::Run, test};

    #[test]
    fn the_panel_says_what_stands_in_the_way() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        for (permission, says) in [
            (Permission::Denied, t!("permission-ask")),
            (Permission::Granted, t!("permission-granted")),
            (Permission::Blocked, t!("permission-blocked")),
        ] {
            rt.state.recorder.permission = Some(permission);
            rt.invalidate();
            rt.frame(0.0);
            let shown = rt.elements();
            assert!(shown.iter().any(|e| e.text.as_deref() == Some(says.as_str())), "{says}");
            let settings = shown.iter().any(|e| e.label.as_deref() == Some("Open settings"));
            assert_eq!(settings, permission == Permission::Blocked);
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
