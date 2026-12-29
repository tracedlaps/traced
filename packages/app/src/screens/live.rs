//! The recording as it happens.
//! A stub with the real contract: the speed, the track, the lap clock and Stop.

use rune::{Cx, El, Tx, el, text};
use traced_core::{gps::GPSFix, track::LiveStatus};

use crate::{
    prefs::MapView,
    recorder::{Kind, Run},
    scenes::Scene,
    state::{Route, State},
    theme::{self, theme},
    track_view::live_track,
    widgets::{self, Press},
};

#[derive(Default)]
pub struct Ui {}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, live) = (theme(s, cx), &s.recorder.live);
    let number = |style, value| text("").font(style).live_text_reflow(value);
    widgets::page()
        .child(number(theme::speed(), &live.speed))
        .child(el().w_full().grow(1.0).min_h(0.0).children(live_track(p, cx, &s.recorder, s.live_map)))
        .child(number(theme::clock(), &live.lap))
        .child(number(theme::small(), &live.status).color(p.muted))
        .child(widgets::button(p, widgets::Kind::Stop, t!("stop")).press_if(true, |s: &mut State, _: &mut Tx| s.stop()))
}

/// Into a lap on the first preset, 200 m from its start.
fn timed(s: &mut State) {
    s.show(Route::Live);
    let track = s.saved_tracks[0].clone();
    let mut run = Run::still(Kind::Recording, Some(track.clone()));
    let (now, at) = (run.clock.now(), track.point_at(200.0));
    run.fix = Some(GPSFix { latitude: at.y(), longitude: at.x(), ..Default::default() });
    run.session.as_mut().unwrap().status = LiveStatus::InProgress { lap_anchor: now, sector_anchor: now, sector: 1 };
    s.recorder.run = Some(run);
}

pub const SCENES: &[Scene] = &[
    ("live", timed),
    ("live-whole", |s| {
        timed(s);
        s.live_map = MapView::Overview;
    }),
];
