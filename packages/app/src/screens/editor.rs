//! A track on the map: draw it, place its gates, save it.
//! A stub with the real contract.

use rune::{Cx, El};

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
    widgets::page().child(widgets::h1(p, t!("create-track")))
}

pub const SCENES: &[Scene] = &[("editor", |s| s.show(Route::NewTrack))];
