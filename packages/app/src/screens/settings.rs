//! The Settings tab: the choices, backup, the tutorial and safety notice again, updates and, on a debug phone,
//! the developer switches.

use rune::{Cx, El};

use super::{backup, onboarding, updates};
use crate::{
    i18n,
    prefs::{Choice, Language, MapView, Theme},
    recorder::Recorder,
    scenes::Scene,
    state::{Route, State},
    theme::{Palette, theme},
    units::Units,
    widgets::{self, Kind, button, checkbox, h2, section},
};

#[derive(Default)]
pub struct Ui {
    /// Show the developer switches as a debug phone does: for scenes.
    developer: bool,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    // Debug builds only: none of this is for drivers.
    let developer = s.settings.developer || cfg!(all(debug_assertions, target_os = "android"));
    let tutorial = section(p)
        .child(h2(p, t!("tutorial")))
        .child(button(p, Kind::Secondary, t!("tutorial-replay")).on_press(|s: &mut State| s.set_onboarded(false)));
    let content = widgets::scroll()
        .child(choice::<Units>(p, s))
        .child(choice::<Language>(p, s))
        .child(choice::<Theme>(p, s))
        .child(choice::<MapView>(p, s))
        .child(backup::view(s, cx))
        .child(tutorial)
        .child(section(p).child(h2(p, t!("safety-title"))).child(widgets::reasons(p, onboarding::safety())))
        .child(updates::view(s, cx))
        .children(developer.then(|| switches(p, &s.recorder)));
    widgets::page().child(widgets::h1(p, t!("settings"))).child(content)
}

/// A preference's heading and a button per option.
fn choice<T: Choice>(p: &Palette, s: &State) -> El {
    let options = T::OPTIONS.iter().map(|&(o, _)| (o, o.label()));
    section(p).child(h2(p, i18n::tr(T::KEY))).child(widgets::choices(p, options, T::of(s), State::choose))
}

fn switches(p: &Palette, r: &Recorder) -> El {
    section(p)
        .child(h2(p, t!("developer")))
        .child(checkbox(p, t!("mock-drive"), r.use_mock).on_press(|s: &mut State| s.recorder.use_mock ^= true))
        .child(
            checkbox(p, t!("force-location-manager"), r.force_location_manager)
                .on_press(|s: &mut State| s.recorder.force_location_manager ^= true),
        )
}

pub const SCENES: &[Scene] = &[
    ("settings", |s| s.show(Route::Settings)),
    ("settings-developer", |s| {
        s.show(Route::Settings);
        s.settings.developer = true;
    }),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test;

    #[test]
    fn choices_apply_at_once_and_survive_a_restart() {
        let mut rt = test::app_at((412.0, 2400.0), true);
        rt.state.show(Route::Settings);
        rt.frame(0.0);
        for label in ["Imperial", "Light", "Whole track", "Português"] {
            rt.click_by_role("button", label);
        }
        rt.frame(1.0);
        assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some("Escuro")), "in Portuguese");
        let s = State::new(rt.state.storage.clone());
        assert_eq!((s.units, s.language, s.theme, s.live_map), (Units::Imperial, Language::Portuguese, Theme::Light, MapView::Overview));
    }

    #[test]
    fn the_tutorial_shows_again() {
        let mut rt = test::app_at((412.0, 2400.0), true);
        rt.state.show(Route::Settings);
        rt.frame(0.0);
        rt.click_by_role("button", "Show the tutorial again");
        rt.click_by_role("button", "Skip");
        rt.click_by_role("button", "I understand");
        rt.frame(1.0);
        assert!(rt.state.onboarded && *rt.state.route() == Route::Settings);
    }

    #[test]
    fn developer_switches_set_the_recorder() {
        let mut rt = test::app_at((412.0, 2400.0), true);
        SCENES[1].1(&mut rt.state);
        let (mock, force) = (rt.state.recorder.use_mock, rt.state.recorder.force_location_manager);
        rt.frame(0.0);
        rt.click_by_role("checkbox", "Mock drive instead of the GPS");
        rt.click_by_role("checkbox", "LocationManager instead of Fused");
        assert_eq!((rt.state.recorder.use_mock, rt.state.recorder.force_location_manager), (!mock, !force));
    }
}
