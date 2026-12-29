//! This version and newer ones, within Settings.
//! A stub with the real contract.

use rune::{Cx, El};

use crate::{scenes::Scene, state::State, theme::theme, widgets};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    widgets::h2(theme(s, cx), t!("updates"))
}

pub const SCENES: &[Scene] = &[];
