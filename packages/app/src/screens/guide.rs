//! How to let Traced record in the background, in the phone's Settings: no app can switch it on itself.

use rune::{Cx, El, col, row};

use crate::{
    recorder::Guide,
    scenes::Scene,
    state::{Route, State},
    theme::{self, theme},
    widgets::{self, Kind, Press, body, button, h1},
};

#[derive(Default)]
pub struct Ui {
    /// Done was pressed while Traced still isn't allowed.
    not_yet: bool,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let killed = s.recorder.guide == Some(Guide::Killed);
    let (title, why) = if killed { (t!("guide-killed-title"), t!("guide-killed")) } else { (t!("guide-title"), t!("guide-why")) };
    let steps = [t!("guide-step-settings"), t!("guide-step-battery"), t!("guide-step-allow")];
    let steps = steps
        .into_iter()
        .zip(1..)
        .map(|(step, n)| row().child(body(p, format!("{n}.")).min_w(theme::body().size * 1.25)).child(body(p, step).grow(1.0)));
    let page = widgets::scroll()
        .child(h1(p, title))
        .child(body(p, why))
        .child(col().gap(6.0).children(steps))
        .child(button(p, Kind::Primary, t!("open-settings")).press_if(true, |s: &mut State| s.recorder.open_settings()))
        .children(s.guide.not_yet.then(|| widgets::error(p, t!("guide-not-yet"))))
        .child(button(p, Kind::Secondary, t!("guide-done")).press_if(true, |s: &mut State| s.guide.not_yet = !s.recorder.guide_done()))
        .children((!killed).then(|| button(p, Kind::Link, t!("guide-skip")).press_if(true, |s: &mut State| s.recorder.skip_guide())));
    widgets::page().child(page)
}

pub const SCENES: &[Scene] = &[
    ("guide", |s| {
        s.show(Route::Speed);
        s.recorder.guide = Some(Guide::Start);
        s.guide.not_yet = true;
    }),
    ("guide-killed", |s| {
        s.show(Route::Speed);
        s.recorder.guide = Some(Guide::Killed);
    }),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test;

    #[test]
    fn done_and_not_now_close_it() {
        let mut rt = test::app();
        for (button, scene) in [("Not now", SCENES[0].1), ("Done", SCENES[1].1)] {
            scene(&mut rt.state);
            rt.click_by_role("button", button);
            assert!(rt.state.recorder.guide.is_none());
        }
    }
}
