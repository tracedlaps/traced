//! A lap's speed and elevation against distance, within its results.
//! A stub with the real contract.

use rune::{Cx, El};

use crate::{scenes::Scene, state::State, theme::theme, widgets};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    widgets::h2(theme(s, cx), t!("trace-speed"))
}

pub const SCENES: &[Scene] = &[];
