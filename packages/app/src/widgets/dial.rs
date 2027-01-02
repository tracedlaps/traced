//! The felt g-force, like a car's g-meter: a ball in a bowl rolling opposite the acceleration (braking rolls it up,
//! a right turn left), with each side's g now and its peak. It moves without a rebuild.

use std::f32::consts::{FRAC_PI_4, TAU};

use rune::{Curve, El, LineCap, Path, Shape, TextStyle, canvas, canvas_with_live, col, el, text};

use crate::{
    recorder::Dial,
    theme::{Palette, tabular},
    widgets::small,
};

/// Across, in points, as it's drawn before it's scaled.
pub const SIZE: f32 = 112.0;
const MIDDLE: [f32; 2] = [SIZE / 2.0; 2];
const RIM: f32 = 54.0;
const BALL: f32 = 4.5;
/// Where each of `Dial::sides` is: up, down, left and right.
const SIDES: [[f32; 2]; 4] = [[0.0, -1.0], [0.0, 1.0], [-1.0, 0.0], [1.0, 0.0]];

/// `size` wide; its ball is grey, with "calibrating" below, until `aligned`.
pub fn g_dial(p: &'static Palette, dial: &Dial, aligned: bool, size: f32) -> El {
    let out = |[x, y]: [f32; 2], r: f32| [MIDDLE[0] + x * r, MIDDLE[1] + y * r];
    let line = p.muted.alpha(0.6);
    let rings = [RIM, Dial::BOWL, Dial::BOWL / 2.0].iter().fold(Shape::new(), |shape, &r| {
        let ring = Path::arc(MIDDLE, r, 0.0, TAU);
        shape.fill_path(&ring, p.fg.alpha(0.06)).stroke_path(&ring, 1.1, LineCap::Butt, line)
    });
    let rings = (0..4).fold(rings, |shape, k| {
        let (y, x) = (FRAC_PI_4 + k as f32 * TAU / 4.0).sin_cos();
        shape.segment(out([x, y], Dial::BOWL), out([x, y], RIM), 1.1, LineCap::Butt, line)
    });
    let peaks = dial.peaks.clone();
    let arcs = canvas_with_live(&dial.peaks_rev, move |_, _, shape| {
        let g = peaks.get();
        SIDES.iter().zip([g.braking, g.accelerating, g.right, g.left]).filter(|(_, g)| *g > 0.05).fold(shape, |shape, ([x, y], g)| {
            let (angle, half) = (y.atan2(*x), 40f32.to_radians());
            shape.stroke_path(&Path::arc(MIDDLE, g.min(1.0) * Dial::BOWL, angle - half, angle + half), 1.7, LineCap::Round, p.fg.alpha(0.8))
        })
    });
    let number = |(side, value)| {
        let [x, y] = out(side, (Dial::BOWL + RIM) / 2.0);
        let value = text("").font(tabular(TextStyle::new(9.5, 600.0))).color(p.fg).live_text_reflow(value);
        el().size(24.0, 12.0).center().absolute(x - 12.0, y - 6.0).child(value)
    };
    let ball = el()
        .size(2.0 * BALL, 2.0 * BALL)
        .radius(BALL)
        .fill(if aligned { p.accent } else { p.muted })
        .absolute(MIDDLE[0] - BALL, MIDDLE[1] - BALL)
        .live_offset(dial.ball.smooth_with(Curve::linear(0.1)));
    let face = el()
        .size(SIZE, SIZE)
        .child(canvas(rings).size(SIZE, SIZE))
        .child(arcs.size(SIZE, SIZE).absolute(0.0, 0.0))
        .children(SIDES.into_iter().zip(&dial.sides).map(number))
        .child(ball);
    let face = el().size(size, size).child(face.origin(0.0, 0.0).scale(size / SIZE));
    col().items_center().w(size).child(face).children((!aligned).then(|| small(p, t!("g-calibrating"))))
}
