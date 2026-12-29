//! The laps, splits and braking of a session, within its results.
//! A stub with the real contract.

use rune::{Cx, El};

use crate::{scenes::Scene, state::State, theme::theme, widgets};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    widgets::h2(theme(s, cx), t!("splits"))
}

pub const SCENES: &[Scene] = &[];
