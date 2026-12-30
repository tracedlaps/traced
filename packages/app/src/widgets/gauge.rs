//! The speedometer: a ring with the speed in the middle circle, a needle from its edge, and a mark at the top speed.
//! It moves without a rebuild.

use std::f32::consts::{FRAC_PI_4, TAU};

use rune::{Curve, Easing, El, LineCap, LineJoin, Live, LiveText, Path, Shape, StrokeStyle, canvas, el, text};
use traced_core::speedometer::SpeedometerSnapshot;

use crate::{
    theme::{self, Palette},
    units::Units,
};

/// Where 0 is, clockwise from the right, and how far round the ring goes.
const FROM: f32 = 3.0 * FRAC_PI_4;
const SWEEP: f32 = 6.0 * FRAC_PI_4;
/// The height of the ring for its width.
const HEIGHT: f32 = 0.875;

/// The moving parts, each as a share of the ring.
pub struct Gauge {
    arc: Live<[f32; 2]>,
    needle: Live<f32>,
    top: Live<f32>,
}

impl Default for Gauge {
    fn default() -> Self {
        Self { arc: Live::new([0.0; 2]), needle: Live::new(0.0), top: Live::new(0.0) }
    }
}

impl Gauge {
    pub fn show(&self, speed: SpeedometerSnapshot, units: Units) {
        let max = units.gauge(speed.top_speed_ms);
        let share = |ms: f32| ((f64::from(ms) * units.per_ms()) as f32 / max).clamp(0.0, 1.0);
        let (now, top) = (share(speed.current_speed_ms), share(speed.top_speed_ms));
        self.arc.set([0.0, now]);
        self.needle.set(now * SWEEP);
        self.top.set(top * SWEEP);
    }
}

/// `width` wide, moving with `live` (its parts, the speeds and the digits), or still at 0.
pub fn gauge(p: &Palette, live: Option<(&Gauge, SpeedometerSnapshot, &LiveText)>, units: Units, width: f32) -> El {
    let top = live.map_or(0.0, |(_, speed, _)| speed.top_speed_ms);
    let (max, k) = (units.gauge(top) as usize, width / 358.0);
    let c = width / 2.0;
    let r = c - 2.0;
    let hub = 0.52 * r;
    let on = |r: f32, a: f32| [c + r * a.cos(), c + r * a.sin()];
    let angle = |v: usize| FROM + SWEEP * v as f32 / max as f32;
    let ring = Path::arc([c, c], r - 5.0 * k, FROM, FROM + SWEEP);
    // Joined, or a gap shows at each bend.
    let joined = StrokeStyle::new().with_cap(LineCap::Butt).with_join(LineJoin::Round);
    let band = |color| Shape::new().stroke_path_styled(&ring, 10.0 * k, &joined, color);
    let layer = |shape: Shape| canvas(shape).size(width, width).absolute(0.0, 0.0);
    let turned = |shape: Shape, by: &Live<f32>| layer(shape).live_rotation(by.smooth_with(Curve::tween(0.6, Easing::EASE_OUT)));

    let major = if max > 240 { 40 } else { 20 };
    let ticks = (0..=max).step_by(major / 4).fold(Shape::new(), |shape, v| {
        let (length, width, color) = match v {
            _ if v % major == 0 => (16.0, 3.0, p.fg),
            _ if v % (major / 2) == 0 => (10.0, 1.5, p.muted),
            _ => (6.0, 1.5, p.muted),
        };
        shape.segment(on(r - 14.0 * k, angle(v)), on(r - (14.0 + length) * k, angle(v)), width * k, LineCap::Butt, color)
    });
    // Over the needle, so on a halo of the background.
    let label = |v: usize| {
        let [x, y] = on(r - 47.0 * k, angle(v));
        let digits = |color, x: f32, y: f32| {
            let digits = text(v.to_string()).font(theme::fixed(20.0 * k, 600.0)).color(color);
            el().size(0.0, 0.0).center().absolute(x, y).child(digits)
        };
        let halo = (0..8).map(move |i| f32::from(i as u8) * TAU / 8.0).map(move |a| digits(p.bg, x + 2.5 * a.cos(), y + 2.5 * a.sin()));
        halo.chain([digits(p.fg, x, y)]).collect::<Vec<_>>()
    };
    let ink = if live.is_some() { p.accent } else { p.muted };
    let needle = Path::new().polygon([on(hub, FROM - 0.085), on(r - 16.0 * k, FROM), on(hub, FROM + 0.085)]);
    let needle = Shape::new().stroke_path(&needle, 6.0 * k, LineCap::Round, p.bg).fill_path(&needle, ink);
    // On the ring alone, clear of the needle, with a gap either side where it meets the arc.
    let mark = |width: f32, color| (on(r + 2.0, FROM), on(r - 13.0 * k, FROM), width * k, LineCap::Butt, color);
    let mark = [mark(14.0, p.bg), mark(6.0, p.top_speed)].into_iter().fold(Shape::new(), |s, (a, b, w, cap, c)| s.segment(a, b, w, cap, c));

    let digits = |size: f32| theme::fixed(size * k, 700.0).tracking(-2.0 * k).lh(size * k);
    let speed = match live {
        Some((_, now, speed)) => {
            let size = if units.speed_value(now.current_speed_ms).len() > 2 { 94.0 } else { 112.0 };
            text("").font(digits(size)).color(p.fg).live_text_reflow(speed)
        }
        None => text("0").font(digits(112.0)).color(p.muted),
    };
    let unit = text(units.speed_unit()).font(theme::fixed(17.0 * k, 600.0)).color(p.muted);
    let hub = el().size(2.0 * hub, 2.0 * hub).radius(hub).fill(p.card).border(4.0 * k, ink).absolute(c - hub, c - hub);
    el().size(width, width * HEIGHT)
        .child(layer(band(p.line)))
        .children(live.map(|(g, ..)| {
            let arc = layer(band(p.accent));
            arc.live_trim(g.arc.smooth_with(Curve::tween(0.6, Easing::EASE_OUT)))
        }))
        .child(layer(ticks))
        .children(live.filter(|_| top > 0.0).map(|(g, ..)| turned(mark, &g.top)))
        .child(match live {
            Some((g, ..)) => turned(needle, &g.needle),
            None => layer(needle),
        })
        .child(hub)
        .children((0..=max).step_by(major).flat_map(label))
        .child(el().size(0.0, 0.0).center().absolute(c, c - 8.0 * k).child(speed))
        .child(el().size(0.0, 0.0).center().absolute(c, c + 55.0 * k).child(unit))
}
