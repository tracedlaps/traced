//! What surrounds the screens: which one shows, the gates before them, and the insets.
//! A stub: the Core agent adds the tab bar, the bars above, swipes and back.

use rune::{Cx, El, col};

use super::*;
use crate::{
    scenes::Scene,
    state::{Route, State},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let screen = if !s.onboarded {
        onboarding::view(s, cx)
    } else if s.recorder.guide.is_some() {
        guide::view(s, cx)
    } else {
        match s.route() {
            Route::History => history::view(s, cx),
            Route::SavedResults(_) => saved_results::view(s, cx),
            Route::Speed => speed::view(s, cx),
            Route::Tracks => tracks::view(s, cx),
            Route::ShareTrack(_) => share::view(s, cx),
            Route::Import => import::view(s, cx),
            Route::NewTrack | Route::EditTrack(_) => editor::view(s, cx),
            Route::RecordTrack => capture::view(s, cx),
            Route::Results => results::view(s, cx),
            Route::Settings => settings::view(s, cx),
            Route::Live => live::view(s, cx),
        }
    };
    col().grow(1.0).min_h(0.0).pt(top).pr(right).pb(bottom.max(cx.keyboard_inset())).pl(left).child(screen)
}

pub const SCENES: &[Scene] = &[];
