//! The welcome: what Traced does, the safety notice, then each permission.
//! A stub with the real contract.

use rune::{Cx, El};

use crate::{
    scenes::Scene,
    state::State,
    theme::theme,
    widgets::{self, Kind},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    widgets::page()
        .child(widgets::h1(p, t!("welcome-speed")))
        .child(widgets::button(p, Kind::Primary, t!("get-started")).on_press(|s: &mut State| s.set_onboarded(true)))
}

pub const SCENES: &[Scene] = &[("welcome", |s| s.onboarded = false)];
