//! A track's card and GPX, to share or save.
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
    widgets::page().child(widgets::h1(p, t!("share-track")))
}

pub const SCENES: &[Scene] = &[("share", |s| s.show(Route::ShareTrack(uuid::Uuid::from_u128(1))))];
