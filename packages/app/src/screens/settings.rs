//! The Settings tab.
//! A stub with the real contract.

use rune::{Cx, El};

use super::{backup, updates};

use crate::{
    scenes::Scene,
    state::{Route, State},
    theme::theme,
    widgets,
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    widgets::page().child(widgets::h1(p, t!("settings"))).child(backup::view(s, cx)).child(updates::view(s, cx))
}

pub const SCENES: &[Scene] = &[("settings", |s| s.show(Route::Settings))];
