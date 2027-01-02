//! The laps of a session one at a time: its time, its speed and elevation, and where it braked.

use rune::{Cx, El, col, row, text};
use traced_core::{timing::best_lap, track::Lap};
use uuid::Uuid;

use super::{
    lap_chart::{self, Quantity},
    report::{self, Fixes, braking_map, braking_table, fastest, gap, track_of},
};
use crate::{
    scenes::Scene,
    state::{Route, State},
    theme::{self, BORDER, CLEAR, MAX_W, PAD_X, Palette, RADIUS, SMALL_GAP, theme},
    units::lap_time,
    widgets,
};

/// Lap `i` of recording `id`, or of the session just stopped.
pub fn open(s: &mut State, id: Option<Uuid>, i: usize) {
    s.push(Route::Laps(id));
    s.report.chosen = Some(i);
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let (wide, title) = (widgets::wide(cx), widgets::title(p, t!("laps")));
    let found = match *s.route() {
        Route::Laps(Some(id)) => s.recordings.iter().find(|r| r.id == id).map(|r| (Fixes::Saved(id), r.session.as_ref(), r.g.as_ref())),
        _ => s.recorder.last_summary.as_ref().map(|x| (Fixes::Stopped(x.clone()), x.session.as_ref(), x.g.as_ref())),
    };
    let shown = found.and_then(|(fixes, session, g)| {
        let session = session?;
        let laps = session.laps();
        Some((fixes, session, g, s.report.chosen.filter(|&i| i < laps.len()).or_else(|| fastest(laps))?))
    });
    let Some((fixes, session, g, i)) = shown else {
        return widgets::page().child(widgets::top(p, title, None)).child(widgets::note(p, t!("recording-not-found")));
    };
    let (laps, lap) = (session.laps(), &session.laps()[i]);
    let best = best_lap(&s.recordings, session.track_id).map(|(_, lap)| lap);
    let other = best.filter(|&b| b != lap);
    let pills = (laps.len() > 1).then(|| pills(p, laps, best, i));
    let hero = hero(
        p,
        lap,
        other,
        g.and_then(|g| Some(*g.laps.get(i)?).map(|k| (k.braking, k.left.max(k.right)))),
        if wide { 40.0 } else { 64.0 },
    );
    let (mut charts, mut braking) = (Vec::new(), Vec::new());
    if let Some((data, driven)) = s.report.data.as_deref().and_then(|data| Some((data, data.laps.get(i)?))) {
        let pb = other.map(|_| &data.pb);
        let pb_zones = pb.map_or(&[][..], |pb| &pb.zones);
        let chart = |quantity| lap_chart::view(p, s.units, &s.lap_chart, quantity, i + 1, driven, pb);
        let key = (!pb_zones.is_empty()).then(|| {
            let ring = rune::el().size(10.0, 10.0).radius(5.0).border(BORDER, p.fg);
            row().gap(6.0).items_center().child(ring).child(widgets::small(p, t!("pb-braking-point")).shrink())
        });
        let heading = widgets::h3(p, t!("braking-zones-title")).shrink();
        charts.extend([Quantity::Speed, Quantity::Elevation].into_iter().filter_map(chart));
        braking.push(row().flex_wrap().justify_between().items_center().gap(SMALL_GAP).mt(SMALL_GAP).child(heading).children(key));
        if driven.zones.is_empty() {
            braking.push(widgets::body(p, t!("no-braking-zones")));
        } else {
            let (w, h) = (cx.window_width(), cx.window_height());
            let most = if wide { [0.3 * w, 0.5 * h] } else { [w.min(MAX_W) - 2.0 * PAD_X, 0.45 * h] };
            let map = |t| braking_map(p, most, t, &driven.zones, pb_zones, &s.lap_chart.speed);
            braking.extend(track_of(&s.saved_tracks, Some(session)).map(map));
            braking.push(braking_table(p, s.units, &driven.zones, pb_zones));
        }
    }
    // The report it's come to from has mostly loaded it.
    let idle = s.report.data.is_none() && s.report.wanted.is_none();
    let content = widgets::scroll();
    let content = if idle { report::loading(content, fixes, Some(session)) } else { content };
    if wide {
        let top = widgets::top(p, title, pills.map(|pills| pills.min_w(0.0).ml(SMALL_GAP).mr(10.0)));
        let first = col().gap(SMALL_GAP).child(top).child(content.children(charts));
        return widgets::sides(1.25, first, widgets::scroll().child(hero).children(braking));
    }
    let content = content.children(pills).child(hero).children(charts).children(braking);
    widgets::page().child(widgets::top(p, title, None)).child(content)
}

fn pills(p: &Palette, laps: &[Lap], best: Option<&Lap>, shown: usize) -> El {
    let pill = |(i, lap): (usize, &Lap)| {
        let (on, pb) = (i == shown, best == Some(lap));
        let name = t!("lap-n", n: i + 1);
        let title = if pb { format!("{name} · {}", t!("pb")) } else { name.clone() };
        col()
            .center()
            .grow(1.0)
            .min_w(64.0)
            .min_h(56.0)
            .px(10.0)
            .py(6.0)
            .shrink_by(0.0)
            .radius(RADIUS)
            .fill(if on { p.card } else { CLEAR })
            .border(1.5, if on { p.accent } else { p.line })
            .role("button")
            .label(name)
            .checked(on)
            .focus_ring(BORDER, 0.0, p.fg)
            .on_press(move |s: &mut State| s.report.chosen = Some(i))
            .child(text(title).font(theme::text_style(12.0, 600.0)).color(if pb { p.accent_ink } else { p.muted }))
            .child(text(lap_time(lap.duration().as_seconds_f64())).font(theme::number(17.0, 600.0)).color(p.fg))
    };
    row().gap(6.0).scroll_x().scroll_edge_fade(24.0).children(laps.iter().enumerate().map(pill))
}

/// The lap's time against the best, and its hardest braking and cornering.
fn hero(p: &Palette, lap: &Lap, other: Option<&Lap>, g: Option<(f32, f32)>, size: f32) -> El {
    let time = text(lap_time(lap.duration().as_seconds_f64())).font(theme::number_to(size, 700.0, 84.0).tracking(-1.0)).color(p.fg);
    let time = row()
        .flex_wrap()
        .items_baseline()
        .gaps(0.0, 10.0)
        .child(time)
        .children(other.map(|other| gap(p, lap, other).font(theme::number_to(0.5 * size, 700.0, 40.0))));
    let g = g.map(|(braking, lateral)| {
        let line = |name, g: f32| widgets::small(p, format!("{name} {g:.1} g"));
        col().items_end().child(line(t!("short-braking"), braking)).child(line(t!("short-lateral"), lateral))
    });
    row().flex_wrap().justify_between().items_center().gaps(4.0, SMALL_GAP).child(time).children(g)
}

pub const SCENES: &[Scene] = &[
    ("laps", |s| {
        let (older, _) = report::sessions(s);
        report::show(s, Route::Laps(Some(older)));
    }),
    // Its chart touched, 420 m in.
    ("laps-read", |s| {
        SCENES[0].1(s);
        s.lap_chart.speed.at.set(Some(420.0));
    }),
    ("laps-missing", |s| s.show(Route::Laps(Some(Uuid::nil())))),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        screens::report::tests::opened,
        test::{self, says},
    };

    #[test]
    fn a_tapped_lap_opens_and_another_can_be_picked_there() {
        let (mut rt, older) = opened(2400.0);
        test::until(&mut rt, |s| s.report.data.is_some());
        rt.frame(1.0);
        rt.click_by_role("button", "Lap 1");
        assert_eq!((*rt.state.route(), rt.state.report.chosen), (Route::Laps(Some(older)), Some(0)));
        rt.frame(2.0);
        assert!(says(&rt, "Braking zones") && says(&rt, "vs PB"), "with what the report loaded");
        rt.click_by_role("button", "Lap 2");
        assert_eq!(rt.state.report.chosen, Some(1));
        rt.click_by_role("button", "Back");
        assert_eq!(*rt.state.route(), Route::SavedResults(older));
    }
}
