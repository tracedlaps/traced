//! What the session just stopped came to.

use std::sync::Arc;

use rune::{Cx, El, col};

use super::report::{self, Fixes, day, drive, record};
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
    let Some(summary) = s.recorder.last_summary.clone() else {
        let why = if s.recorder.recording() { t!("recording-in-progress") } else { t!("finishing") };
        return widgets::page().key("finishing").child(widgets::body(p, why));
    };
    let fixes = Fixes::Stopped(summary.clone());
    let session = summary.session.as_ref();
    let wide = widgets::wide(cx);
    let [best, laps, figures] = report::view(s, p, fixes, summary.speedometer, session, summary.g.as_ref(), report::best_size(wide));
    let name = report::track_of(&s.saved_tracks, session).map_or_else(|| t!("speedometer"), |t| t.name.clone());
    let title = col().child(widgets::title(p, name)).child(widgets::small(p, t!("results")));
    let top = widgets::top(p, title, None);
    if wide && laps.is_some() {
        let first = col().gap(12.0).child(top).child(widgets::scroll().children(best).children(figures));
        return widgets::sides(1.0, first, widgets::scroll().children(laps));
    }
    widgets::page().child(top).child(widgets::scroll().children([best, laps, figures].into_iter().flatten()))
}

pub const SCENES: &[Scene] = &[
    // A new personal best.
    ("results", |s| {
        let (_, newer) = report::sessions(s);
        s.recorder.last_summary = Some(newer);
        report::show(s, Route::Results);
    }),
    // Neither g-forces nor altitude, and a GPS dropout.
    ("results-plain", |s| {
        let karting = s.saved_tracks[0].clone();
        let mut fixes = drive(&karting, day(0), &[0.9, 1.0]);
        fixes.iter_mut().for_each(|f| f.altitude_m = None);
        fixes.drain(fixes.len() - 20..fixes.len() - 12);
        let (_, mut summary) = record(&s.storage, Some(&karting), fixes);
        summary.g = None;
        s.recorder.last_summary = Some(Arc::new(summary));
        report::show(s, Route::Results);
    }),
    ("results-finishing", |s| s.show(Route::Results)),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::{self, says};

    #[test]
    fn says_why_theres_nothing_yet_then_reports_the_drive() {
        let mut rt = test::app();
        // Stopped, its summary not in yet. Set up by hand: a real stop can finish within a frame.
        rt.state.show(Route::Results);
        rt.frame(0.0);
        assert!(says(&rt, "Finishing…"));
        rt.update(|s, _| {
            s.show(Route::Speed);
            s.start(Some(s.saved_tracks[0].clone()));
        });
        test::until(&mut rt, |s| s.recorder.run.as_ref().is_some_and(|r| r.fix.is_some()));
        rt.update(|s, _| s.push(Route::Results));
        rt.frame(100.0);
        assert!(says(&rt, "Recording in progress."));
        rt.update(|s, _| {
            s.back();
            s.stop();
        });
        test::until(&mut rt, |s| s.report.data.is_some());
        rt.frame(102.0);
        assert!(says(&rt, "Results") && says(&rt, "No completed laps"));
    }
}
