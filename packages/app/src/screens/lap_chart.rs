//! A lap's speed or elevation against distance past the start gate, the PB's dashed alongside, braking zones shaded.
//! Touching it reads both there, moving a crosshair and the numbers without a rebuild.

use std::{cell::Cell, rc::Rc, sync::Arc};

use rune::{El, LineCap, LiveRev, LiveText, Phase, Shape, StrokeStyle, canvas, canvas_with, canvas_with_live, col, el, row, text};

use super::report::{self, Driven};
use crate::{
    scenes::Scene,
    state::Route,
    theme::{self, Palette},
    units::Units,
};

/// The drawing, in its own units; it scales to the screen's width.
const W: f64 = 360.0;
const H: f64 = 190.0;
/// Room for values on the left, zone numbers above and distances below.
const LEFT: f64 = 28.0;
const TOP: f64 = 14.0;
const BOTTOM: f64 = 18.0;

/// What a trace plots, in SI: m/s, or metres above sea level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Quantity {
    Speed,
    Elevation,
}

impl Quantity {
    /// Shown units in one SI unit.
    fn per(self, units: Units) -> f64 {
        if self == Self::Speed { units.per_ms() } else { units.per_m() }
    }

    fn show(self, units: Units, v: f32) -> String {
        if self == Self::Speed { units.speed(v) } else { units.length(v) }
    }
}

#[derive(Default)]
pub struct Ui {
    speed: Reading,
    elevation: Reading,
}

/// Where a chart is touched, and what says so.
#[derive(Clone)]
struct Reading {
    /// Metres in.
    at: Rc<Cell<Option<f64>>>,
    rev: LiveRev,
    /// The distance (or the hint), the lap's value and the PB's.
    text: [LiveText; 3],
}

impl Default for Reading {
    fn default() -> Self {
        Self { at: Rc::default(), rev: LiveRev::new(), text: std::array::from_fn(|_| LiveText::new("")) }
    }
}

/// The traces of the lap and the PB (empty if none), and the axes they share, in shown units.
#[derive(Clone)]
struct Plot {
    quantity: Quantity,
    units: Units,
    lap: Arc<[(f64, f32)]>,
    pb: Arc<[(f64, f32)]>,
    length: f64,
    min: f64,
    max: f64,
    step: f64,
}

impl Plot {
    /// `None` when there's nothing to draw, e.g. elevation without altitude.
    fn new(quantity: Quantity, units: Units, lap: Arc<[(f64, f32)]>, pb: Arc<[(f64, f32)]>) -> Option<Self> {
        let both = || lap.iter().chain(pb.iter());
        let length = both().map(|p| p.0).fold(0.0, f64::max);
        let per = quantity.per(units);
        let (lo, hi) = both().map(|p| p.1 as f64 * per).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
        // Speeds from standstill; elevation at least 5 m or ft tall, so GPS noise on a flat track stays flat.
        let (lo, hi) = if quantity == Quantity::Speed { (0.0, hi) } else { (lo, hi.max(lo + 5.0)) };
        if lap.is_empty() || length <= 0.0 || hi <= lo {
            return None;
        }
        let step = nice(hi - lo);
        let (min, max) = ((lo / step).floor() * step, (hi / step).ceil() * step);
        Some(Self { quantity, units, lap, pb, length, min, max, step })
    }

    fn x(&self, d: f64) -> f64 {
        LEFT + d / self.length * (W - LEFT)
    }

    /// Of a value in shown units.
    fn y(&self, v: f64) -> f64 {
        TOP + (1.0 - (v - self.min) / (self.max - self.min)) * (H - TOP - BOTTOM)
    }

    /// A trace point, `k` points to a unit of the drawing.
    fn point(&self, (d, v): (f64, f32), k: f64) -> [f32; 2] {
        [(self.x(d) * k) as f32, (self.y(v as f64 * self.quantity.per(self.units)) * k) as f32]
    }

    /// The distance a touch `x` of the chart's width in is at.
    fn distance(&self, x: f64) -> f64 {
        ((x * W - LEFT) / (W - LEFT) * self.length).clamp(0.0, self.length)
    }

    fn values(&self) -> impl Iterator<Item = f64> {
        (0..=((self.max - self.min) / self.step).round() as usize).map(|i| self.min + i as f64 * self.step)
    }
}

impl Reading {
    fn show(&self, plot: &Plot) {
        let value = |trace, d| value_at(trace, d).map(|v| plot.quantity.show(plot.units, v));
        let texts = match self.at.get() {
            None => [t!("trace-hint"), String::new(), String::new()],
            Some(d) => {
                let lap = value(&plot.lap, d);
                let sep = if lap.is_some() { " ·" } else { "" };
                let pb = value(&plot.pb, d).map(|v| format!("· {} {v}", t!("pb")));
                [format!("{}{sep}", plot.units.length(d)), lap.unwrap_or_default(), pb.unwrap_or_default()]
            }
        };
        self.text.iter().zip(texts).for_each(|(text, s)| _ = text.set(s));
    }
}

/// `lap`'s chart, the PB's trace alongside if given; `None` with nothing to plot.
pub fn view(
    p: &'static Palette,
    units: Units,
    ui: &Ui,
    quantity: Quantity,
    number: usize,
    lap: &Driven,
    pb: Option<&Driven>,
) -> Option<El> {
    let (title, reading, trace, best) = match quantity {
        Quantity::Speed => (t!("trace-speed"), &ui.speed, &lap.speed, pb.map(|pb| &pb.speed)),
        Quantity::Elevation => (t!("trace-elevation"), &ui.elevation, &lap.elevation, pb.map(|pb| &pb.elevation)),
    };
    let plot = Plot::new(quantity, units, trace.clone(), best.cloned().unwrap_or_default())?;
    reading.show(&plot);

    let key =
        |style: StrokeStyle, color| canvas(Shape::new().stroke_styled([[0.0, 1.0], [18.0, 1.0]], false, 2.0, style, color)).size(18.0, 2.0);
    let words = |s: String| text(s).font(theme::text_style(14.4, 400.0)).color(p.muted);
    let legend = row()
        .mt(theme::GAP)
        .gap(theme::GAP)
        .items_center()
        .child(words(title.clone()).font(theme::text_style(14.4, 700.0)))
        .child(row().gap(6.0).items_center().child(key(dash(&[]), p.accent)).child(words(t!("trace-lap", lap: number))))
        .children((!plot.pb.is_empty()).then(|| {
            let name = words(t!("pb")).font(theme::text_style(14.4, 700.0)).color(p.accent);
            row().gap(6.0).items_center().child(key(dash(&[4.0, 3.0]), p.muted)).child(name)
        }));
    let part = |i: usize, style, color| text("").font(theme::tabular(style)).color(color).live_text_reflow(&reading.text[i]);
    let readout = row()
        .gap(4.0)
        .min_h(theme::body().size * 1.4)
        .child(part(0, theme::body(), p.muted))
        .child(part(1, theme::h3(), p.fg))
        .child(part(2, theme::body(), p.muted));

    let zones: Vec<_> = lap.zones.iter().map(|z| (z.at_m, z.end_m)).collect();
    let label = |s: String| text(s).font(theme::tabular(theme::text_style(9.5, 400.0))).color(p.muted);
    // Centred on a point of the drawing.
    let at = |x: f64, y: f64, s: String| el().absolute_frac((x / W) as f32, (y / H) as f32).size(0.0, 0.0).center().child(label(s));
    let d_step = nice(plot.length * units.per_m()) / units.per_m();
    let mut chart = col().w_full().aspect_ratio((W / H) as f32).child(lines(p, plot.clone(), zones.clone()));
    for v in plot.values() {
        let end = el().absolute_frac(0.0, (plot.y(v) / H) as f32).w_frac(((LEFT - 4.0) / W) as f32).h(0.0);
        chart = chart.child(end.items_center().justify_end().child(label(axis(v))));
    }
    for i in 0..=(plot.length / d_step) as usize {
        let d = i as f64 * d_step;
        chart = chart.child(at(plot.x(d), H - 7.0, axis(d * units.per_m())));
    }
    for (n, &(from, to)) in zones.iter().enumerate() {
        chart = chart.child(at((plot.x(from) + plot.x(to)) / 2.0, TOP - 6.0, (n + 1).to_string()));
    }

    let (touched, plot) = (reading.clone(), Rc::new(plot));
    let cross = crosshair(p, plot.clone(), reading).key(format!("{quantity:?}-{number}"));
    let chart = chart
        .child(cross)
        .role("img")
        .label(title)
        // Sideways reads; up and down still scrolls, and the tabs don't swipe.
        .on_drag_any(move |drag, tx| {
            tx.live_only();
            if drag.phase != Phase::Up {
                touched.at.set(Some(plot.distance((drag.x / drag.w) as f64)));
                touched.show(&plot);
                touched.rev.bump();
            }
        })
        .touch_drag_axis(true);
    Some(col().gap(4.0).child(legend).child(readout).child(chart))
}

fn dash(array: &[f32]) -> StrokeStyle {
    StrokeStyle::new().with_cap(LineCap::Butt).with_dash_array(array)
}

fn fill(el: El) -> El {
    el.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
}

/// The zones, grid and traces.
fn lines(p: &'static Palette, plot: Plot, zones: Vec<(f64, f64)>) -> El {
    fill(canvas_with(move |[w, _], _| {
        let k = w as f64 / W;
        let at = |x: f64, y: f64| [(x * k) as f32, (y * k) as f32];
        let mut shape = zones.iter().fold(Shape::new(), |shape, &(from, to)| {
            let ([x, y], [w, h]) = (at(plot.x(from), TOP), at((plot.x(to) - plot.x(from)).max(1.0), H - TOP - BOTTOM));
            shape.rect([x, y, w, h], p.stop.alpha(0.15))
        });
        for v in plot.values() {
            shape = shape.segment(at(LEFT, plot.y(v)), at(W, plot.y(v)), k as f32, LineCap::Butt, p.line);
        }
        let points = |trace: &[(f64, f32)]| trace.iter().map(|&f| plot.point(f, k)).collect::<Vec<_>>();
        let dashed = StrokeStyle::new().with_dash_array([4.0 * k as f32, 3.0 * k as f32]);
        shape.stroke_styled(points(&plot.pb), false, 2.0 * k as f32, dashed, p.muted).stroke(points(&plot.lap), 2.0 * k as f32, p.accent)
    }))
}

/// A line at the touched distance, and a dot on each trace there.
fn crosshair(p: &'static Palette, plot: Rc<Plot>, reading: &Reading) -> El {
    let touched = reading.at.clone();
    fill(canvas_with_live(&reading.rev, move |[w, _], _, shape| {
        let Some(d) = touched.get() else { return shape };
        let k = w as f64 / W;
        let [x, top] = [(plot.x(d) * k) as f32, (TOP * k) as f32];
        let shape = shape.segment([x, top], [x, ((H - BOTTOM) * k) as f32], k as f32, LineCap::Butt, p.muted);
        [(&plot.pb, p.muted), (&plot.lap, p.accent)].into_iter().fold(shape, |shape, (trace, color)| {
            let Some(v) = value_at(trace, d) else { return shape };
            let [x, y] = plot.point((d, v), k);
            let dot = |shape: Shape, r: f64, color| {
                let r = (r * k) as f32;
                shape.rounded_rect([x - r, y - r, 2.0 * r, 2.0 * r], r, color)
            };
            dot(dot(shape, 5.0, p.bg), 3.0, color)
        })
    }))
}

/// A round step (1, 2 or 5 × a power of ten) splitting `span` into at most 5.
fn nice(span: f64) -> f64 {
    let p = 10f64.powf(span.log10().floor());
    [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * p).find(|s| span / s <= 5.0).unwrap_or(10.0 * p)
}

/// An axis value, without float noise (499.99999 ft).
fn axis(v: f64) -> String {
    format!("{}", (v * 10.0).round() / 10.0)
}

/// The value `d` metres in, between the fixes either side; `None` outside the trace.
fn value_at(trace: &[(f64, f32)], d: f64) -> Option<f32> {
    let i = trace.partition_point(|p| p.0 < d);
    let ((d0, v0), (d1, v1)) = (*trace.get(i.checked_sub(1)?)?, *trace.get(i)?);
    Some(if d1 > d0 { v0 + (v1 - v0) * ((d - d0) / (d1 - d0)) as f32 } else { v1 })
}

pub const SCENES: &[Scene] = &[("lap-chart", |s| {
    let (older, _) = report::sessions(s);
    report::show(s, Route::SavedResults(older));
    s.lap_chart.speed.at.set(Some(300.0));
    s.lap_chart.elevation.at.set(Some(600.0));
})];

#[cfg(test)]
mod tests {
    use rune::{Runtime, TouchPhase};

    use super::*;
    use crate::{state::State, test};

    /// The chart scene, its report loaded again as the screen does, and the speed chart's place.
    fn charted(height: f32) -> (Runtime<State>, [f32; 4]) {
        let mut rt = test::app_at((412.0, height), true);
        SCENES[0].1(&mut rt.state);
        rt.state.lap_chart = Default::default();
        let preset = rt.state.report.data.clone().unwrap();
        test::until(&mut rt, |s| s.report.data.as_ref().is_some_and(|d| !Arc::ptr_eq(d, &preset)));
        for i in 0..10 {
            rt.frame(1.0 + f64::from(i) * 0.1);
        }
        let chart = rt.elements().into_iter().find(|e| e.role == "img" && e.label.as_deref() == Some("Speed"));
        (rt, chart.unwrap().rect)
    }

    fn touch(rt: &mut Runtime<State>, phase: TouchPhase, x: f32, y: f32, t: f64) {
        rt.touch(1, phase, x, y, t);
        rt.frame(t);
    }

    #[test]
    fn a_touch_reads_both_laps_without_a_rebuild() {
        let (mut rt, [x, y, w, h]) = charted(2400.0);
        let text = |rt: &Runtime<State>, i: usize| rt.state.lap_chart.speed.text[i].get().to_string();
        assert_eq!(text(&rt, 0), "Touch the chart to read it.");
        rt.check_live_only(false);
        let commits = rt.stats.commits;
        touch(&mut rt, TouchPhase::Started, x + 0.3 * w, y + h / 2.0, 3.0);
        let first = rt.state.lap_chart.speed.at.get().expect("a press reads");
        for i in 1..=5 {
            touch(&mut rt, TouchPhase::Moved, x + (0.3 + 0.08 * i as f32) * w, y + h / 2.0, 3.0 + 0.016 * f64::from(i));
        }
        touch(&mut rt, TouchPhase::Ended, x + 0.7 * w, y + h / 2.0, 3.2);
        let last = rt.state.lap_chart.speed.at.get().unwrap();
        assert!(last > first + 200.0, "{first} {last}");
        assert!(text(&rt, 0).ends_with("m ·") && text(&rt, 1).ends_with("km/h") && text(&rt, 2).starts_with("· PB "));
        assert_eq!(rt.stats.commits, commits);
        assert_eq!(rt.state.lap_chart.elevation.at.get(), None);
    }

    #[test]
    fn a_vertical_drag_on_it_scrolls_the_page() {
        let (mut rt, [x, y, w, h]) = charted(1500.0);
        let route = *rt.state.route();
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        assert!(y < 1400.0, "on screen");
        touch(&mut rt, TouchPhase::Started, x, y, 3.0);
        for i in 1..=6 {
            touch(&mut rt, TouchPhase::Moved, x, y - 30.0 * i as f32, 3.0 + 0.016 * f64::from(i));
        }
        touch(&mut rt, TouchPhase::Ended, x, y - 180.0, 3.4);
        let chart = rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Speed") && e.role == "img").unwrap();
        assert!(chart.rect[1] < y - h / 2.0 - 50.0, "{:?} {y}", chart.rect);
        assert_eq!(*rt.state.route(), route);
    }

    #[test]
    fn nice_steps_are_round() {
        assert_eq!([nice(130.0), nice(2600.0), nice(40.0), nice(9.0)], [50.0, 1000.0, 10.0, 2.0]);
    }

    #[test]
    fn value_at_interpolates_inside_the_trace() {
        let trace = [(0.0, 10.0), (10.0, 20.0), (30.0, 10.0)];
        assert_eq!([value_at(&trace, 5.0), value_at(&trace, 20.0), value_at(&trace, 31.0)], [Some(15.0), Some(15.0), None]);
    }
}
