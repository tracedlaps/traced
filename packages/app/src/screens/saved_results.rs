//! A saved recording: replay, delete, change its track.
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
    widgets::page().child(widgets::h1(p, t!("results")))
}

pub const SCENES: &[Scene] = &[("saved_results", |s| s.show(Route::SavedResults(uuid::Uuid::nil())))];
