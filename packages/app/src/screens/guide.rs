//! How to let Traced record in the background.
//! A stub with the real contract.

use rune::{Cx, El};

use crate::{
    recorder::Guide,
    scenes::Scene,
    state::{Route, State},
    theme::theme,
    widgets,
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    widgets::page().child(widgets::h1(p, t!("guide-title")))
}

pub const SCENES: &[Scene] = &[("guide", |s| {
    s.show(Route::Speed);
    s.recorder.guide = Some(Guide::Start);
})];
