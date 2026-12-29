//! The recording as it happens.
//! A stub with the real contract: the speed, the lap clock and Stop.

use rune::{Cx, El, Tx, text};

use crate::{
    scenes::Scene,
    state::{Route, State},
    theme::{self, theme},
    widgets::{self, Kind, Press},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, live) = (theme(s, cx), &s.recorder.live);
    let number = |style, value| text("").font(style).live_text_reflow(value);
    widgets::page()
        .child(number(theme::speed(), &live.speed))
        .child(number(theme::clock(), &live.lap))
        .child(number(theme::small(), &live.status).color(p.muted))
        .child(widgets::button(p, Kind::Stop, t!("stop")).press_if(true, |s: &mut State, _: &mut Tx| s.stop()))
}

pub const SCENES: &[Scene] = &[("live", |s| s.show(Route::Live))];
