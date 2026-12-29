//! What a session came to.
//! A stub with the real contract.

use rune::{Cx, El};

use super::{lap_chart, report};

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
    widgets::page().child(widgets::h1(p, t!("results"))).child(report::view(s, cx)).child(lap_chart::view(s, cx))
}

pub const SCENES: &[Scene] = &[("results", |s| s.show(Route::Results))];
