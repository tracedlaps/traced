//! Every colour, text style and size in the app, from `main.css`, `map.css` and the share card.
//! Change a colour here and it changes everywhere; nothing else may name one (a test checks).

use std::cell::Cell;

use rune::{Color, Cx, TextStyle};

use crate::{prefs::Theme, state::State};

/// The colours of one appearance.
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    /// Secondary text, inactive tabs.
    pub muted: Color,
    /// Borders, dividers, tag and row fills.
    pub line: Color,
    pub accent: Color,
    /// Text and icons on `accent` or `stop`.
    pub on_accent: Color,
    /// Stop buttons, errors, braking.
    pub stop: Color,
    /// Pace only: faster than the best.
    pub ahead: Color,
    /// Pace only: slower than the best.
    pub behind: Color,
    /// Sector identity only, never pace: sector `k` is `sectors[k % 4]`.
    pub sectors: [Color; 4],
    pub shadow: Color,
    pub map: MapColors,
    pub card: CardColors,
}

/// What's drawn over map imagery, the same in both appearances.
pub struct MapColors {
    /// Under the sectors, and the part of a replay still ahead.
    pub faint: Color,
    /// Gates, handle borders, the dot's ring.
    pub light: Color,
    /// The start/finish gate and the start handle.
    pub dark: Color,
    pub midpoint: Color,
    /// Around the position dot.
    pub halo: Color,
    pub attribution_bg: Color,
    pub attribution_fg: Color,
}

/// The share card, dark whatever the appearance.
pub struct CardColors {
    pub bg: Color,
    pub pill: Color,
    pub muted: Color,
    pub fg: Color,
    pub accent: Color,
    pub outline: Color,
}

// A colour with more than one use is named here, once.
/// The brand. The share card and the map follow it too.
const ACCENT: Color = rgb(0xea580c);
const RED: Color = rgb(0xdc2626);
const WHITE: Color = rgb(0xffffff);
const BLACK: Color = rgb(0x000000);
/// The light background, and text on dark.
const PAPER: Color = rgb(0xfafaf9);
/// Text on light.
const INK: Color = rgb(0x1c1917);
/// Secondary text, and borders and fills, on dark.
const DIM: Color = rgb(0xa8a29e);
const DARK_LINE: Color = rgb(0x292524);

const MAP: MapColors = MapColors {
    faint: fade(WHITE, 0.5),
    light: WHITE,
    dark: INK,
    midpoint: fade(WHITE, 0.53),
    halo: fade(BLACK, 0.2),
    attribution_bg: fade(WHITE, 0.8),
    attribution_fg: rgb(0x333333),
};

const CARD: CardColors =
    CardColors { bg: rgb(0x111317), pill: DARK_LINE, muted: DIM, fg: PAPER, accent: ACCENT, outline: fade(PAPER, 0.12) };

pub const LIGHT: Palette = Palette {
    bg: PAPER,
    fg: INK,
    muted: rgb(0x78716c),
    line: rgb(0xe7e5e4),
    accent: ACCENT,
    on_accent: WHITE,
    stop: RED,
    ahead: rgb(0x16a34a),
    behind: RED,
    sectors: [rgb(0x2563eb), rgb(0x0891b2), rgb(0x4f46e5), rgb(0x64748b)],
    shadow: fade(BLACK, 0.2),
    map: MAP,
    card: CARD,
};

pub const DARK: Palette = Palette { bg: rgb(0x0c0a09), fg: PAPER, muted: DIM, line: DARK_LINE, ..LIGHT };

/// No colour.
pub const CLEAR: Color = Color::TRANSPARENT;

/// The preference's palette, else the system's.
pub fn theme(s: &State, cx: &Cx<State>) -> &'static Palette {
    let dark = match s.theme {
        Theme::System => cx.system_dark(),
        chosen => chosen == Theme::Dark,
    };
    if dark { &DARK } else { &LIGHT }
}

/// `0xRRGGBB` as Rune's linear colour, usable in a `const`.
const fn rgb(hex: u32) -> Color {
    Color { r: linear(hex >> 16), g: linear(hex >> 8), b: linear(hex), a: 1.0 }
}

/// `color` at opacity `a`: `Color::alpha`, usable in a `const`.
const fn fade(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

/// The sRGB decode of `Color::srgb`, which isn't `const`.
const fn linear(channel: u32) -> f32 {
    let c = (channel & 0xff) as f32 / 255.0;
    if c <= 0.04045 {
        return c / 12.92;
    }
    let x = (c + 0.055) / 1.055;
    // x^2.4 = x² · (x²)^(1/5), the fifth root by Newton.
    let (x2, mut root, mut i) = (x * x, 1.0f32, 0);
    while i < 16 {
        root -= (root * root * root * root * root - x2) / (5.0 * root * root * root * root);
        i += 1;
    }
    x2 * root
}

// Sizes, in points.
pub const GAP: f32 = 16.0;
pub const SMALL_GAP: f32 = 8.0;
/// Screen padding at the sides, and above and below.
pub const PAD_X: f32 = 16.0;
pub const PAD_Y: f32 = 24.0;
pub const RADIUS: f32 = 12.0;
pub const BORDER: f32 = 2.0;
/// The smallest side of anything touched.
pub const TOUCH: f32 = 40.0;
/// Content's widest, except maps.
pub const MAX_W: f32 = 480.0;
pub const ICON: f32 = 24.0;
/// What disabled controls fade to.
pub const DISABLED: f32 = 0.4;

thread_local!(static TEXT_SCALE: Cell<f32> = const { Cell::new(1.0) });

/// The system's font size setting, set by the root view before anything is built.
pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.set(scale);
}

/// `size` CSS pixels at `weight`, at the system's text size, lines 1.4 as `main.css`.
pub fn text_style(size: f32, weight: f32) -> TextStyle {
    let size = size * TEXT_SCALE.get();
    TextStyle::new(size, weight).lh(size * 1.4)
}

/// Digits of one width, so changing numbers don't jitter.
pub fn tabular(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

/// A number that changes: tabular, on a tight line.
fn number(size: f32) -> TextStyle {
    let style = tabular(text_style(size, 700.0));
    style.lh(style.size * 1.15)
}

pub fn body() -> TextStyle {
    text_style(16.0, 400.0)
}
pub fn small() -> TextStyle {
    text_style(13.6, 400.0)
}
pub fn h1() -> TextStyle {
    text_style(24.0, 700.0)
}
pub fn h2() -> TextStyle {
    text_style(17.6, 700.0)
}
pub fn h3() -> TextStyle {
    text_style(16.0, 700.0)
}
/// An empty state's title.
pub fn strong() -> TextStyle {
    text_style(20.0, 700.0)
}
pub fn button() -> TextStyle {
    let style = text_style(17.6, 600.0);
    style.lh(style.size * 1.2)
}
/// One of a row of options.
pub fn choice() -> TextStyle {
    let style = text_style(16.0, 600.0);
    style.lh(style.size * 1.2)
}
pub fn tab() -> TextStyle {
    text_style(12.0, 400.0)
}
/// `size` until the system's text makes it `max`.
fn capped(size: f32, max: f32) -> TextStyle {
    let size = (size * TEXT_SCALE.get()).min(max);
    TextStyle::new(size, 400.0).lh(size * 1.4)
}
/// A tab's name. Five of them share the width.
pub fn tab_label() -> TextStyle {
    capped(12.0, 15.6)
}
/// A chart's numbers, which have the room the drawing leaves them.
pub fn axis() -> TextStyle {
    tabular(capped(9.5, 11.5))
}
/// The speedometer. It's large already: at the system's text size, three digits wouldn't fit beside the g-dial.
pub fn speed() -> TextStyle {
    tabular(TextStyle::new(96.0, 700.0).lh(110.0))
}
/// The lap clock.
pub fn clock() -> TextStyle {
    number(48.0)
}
/// The welcome's lap time.
pub fn lap() -> TextStyle {
    number(32.0)
}
/// The sector clock and the live delta.
pub fn split() -> TextStyle {
    number(28.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn const_colours_match_runes() {
        for v in 0..256 {
            let (ours, theirs) = (rgb(v << 16 | v << 8 | v), Color::srgb(v << 16 | v << 8 | v));
            assert!((ours.r - theirs.r).abs() < 1e-6, "{v}: {} {}", ours.r, theirs.r);
        }
        assert_eq!(DARK.accent.hex(), "#ea580cff");
        assert_eq!(LIGHT.bg.hex(), "#fafaf9ff");
    }

    /// No colour is written twice, so changing one is changing one line.
    #[test]
    fn each_colour_is_written_once() {
        let src = include_str!("theme.rs").split("#[cfg(test)]").next().unwrap();
        let mut hexes: Vec<_> = src.match_indices("rgb(0x").map(|(i, m)| &src[i + m.len()..][..6]).collect();
        hexes.sort();
        assert!(hexes.is_sorted_by(|a, b| a < b), "{hexes:?}");
    }

    /// Colours are only named here.
    #[test]
    fn no_colours_elsewhere() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, found);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("theme.rs") {
                    let src = std::fs::read_to_string(&path).unwrap();
                    for (n, line) in src.lines().enumerate() {
                        let hex_literal = |marker: &str, len: usize| {
                            line.match_indices(marker).any(|(i, _)| {
                                let digits = line[i + marker.len()..].chars().take_while(char::is_ascii_hexdigit).count();
                                digits == len || len == 3 && digits == 8
                            })
                        };
                        let named = ["Color::", "Color {", "srgb", "oklch", "rune::hex"].iter().any(|p| line.contains(p));
                        if named || hex_literal("\"#", 6) || hex_literal("\"#", 3) || hex_literal("0x", 6) {
                            found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut found);
        assert!(found.is_empty(), "colours outside theme.rs:\n{}", found.join("\n"));
    }
}
