//! The Settings tab: the choices, backup, the tutorial and safety notice again, updates and, on a debug phone,
//! the developer switches.

use rune::{Cx, El, col, row};

use super::{backup, onboarding, updates};
use crate::{
    i18n,
    prefs::{Choice, Language, Theme},
    recorder::Recorder,
    scenes::Scene,
    state::{Route, State},
    theme::{GAP, Palette, SMALL_GAP, WIDE, theme},
    units::Units,
    widgets::{self, checkbox, h2, icons, section},
};

#[derive(Default)]
pub struct Ui {
    /// Show the developer switches as a debug phone does: for scenes.
    developer: bool,
    /// The safety notice is open.
    safety: bool,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    // Debug builds only: none of this is for drivers.
    let developer = s.settings.developer || cfg!(all(debug_assertions, target_os = "android"));
    let tutorial = widgets::link(p, icons::PLAY, t!("tutorial-replay"), t!("tutorial-about"));
    let safety = widgets::link(p, icons::WARNING, t!("safety-title"), t!("safety-about")).checked(s.settings.safety);
    let more = col()
        .child(backup::view(s, cx))
        .child(tutorial.on_press(|s: &mut State| s.set_onboarded(false)))
        .child(safety.on_press(|s: &mut State| s.settings.safety ^= true))
        .children(s.settings.safety.then(|| widgets::reasons(p, onboarding::safety()).key("safety").py(GAP)))
        .child(updates::view(s, cx));
    let choices = [choice::<Units>(p, s), choice::<Language>(p, s), choice::<Theme>(p, s)];
    let switches = developer.then(|| switches(p, &s.recorder));
    let (page, content) = if widgets::wide(cx) {
        let half = || col().grow(1.0).flex_basis(0.0).min_w(0.0).gap(GAP);
        let halves = row().gap(28.0).items_start().child(half().children(choices).children(switches)).child(half().child(more));
        (widgets::page().max_w(WIDE).py(12.0).gap(12.0), widgets::scroll().child(halves))
    } else {
        (widgets::page(), widgets::scroll().children(choices).child(more.mt(SMALL_GAP)).children(switches))
    };
    page.child(widgets::h1(p, t!("settings"))).child(content)
}

/// A preference's heading and a button per option.
fn choice<T: Choice>(p: &Palette, s: &State) -> El {
    let options = T::OPTIONS.iter().map(|&(o, _)| (o, o.label()));
    col().gap(SMALL_GAP).child(widgets::h3(p, i18n::tr(T::KEY))).child(widgets::choices(p, options, T::of(s), State::choose))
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
    ("settings-safety", |s| {
        s.show(Route::Settings);
        s.settings.safety = true;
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
        for label in ["Imperial", "Light", "Português"] {
            rt.click_by_role("button", label);
        }
        rt.frame(1.0);
        assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some("Escuro")), "in Portuguese");
        let s = State::new(rt.state.storage.clone());
        assert_eq!((s.units, s.language, s.theme), (Units::Imperial, Language::Portuguese, Theme::Light));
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
