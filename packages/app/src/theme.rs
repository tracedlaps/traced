//! Every colour, text style and size in the app.
//! Change a colour here and it changes everywhere; nothing else may name one (a test checks).

use std::{cell::Cell, cmp::Ordering};

use chrono::TimeDelta;
use rune::{Color, Cx, Family, TextStyle};

use traced_core::timing::Pace;

use crate::{prefs::Theme, state::State, units::side};

/// The colours of one appearance.
pub struct Palette {
    pub bg: Color,
    pub fg: Color,
    /// Secondary text, inactive tabs.
    pub muted: Color,
    /// Borders, dividers, tag and row fills, the road under a track.
    pub line: Color,
    /// Boxes set off from the background.
    pub card: Color,
    pub accent: Color,
    /// `accent` for words, readable on `bg`.
    pub accent_ink: Color,
    /// Text and icons on `accent`.
    pub on_accent: Color,
    /// Deleting, the mark on Stop, errors, braking.
    pub stop: Color,
    /// Text on `stop`, and the icon raised out of the tab bar.
    pub on_stop: Color,
    /// Pace only: faster than the best lap.
    pub ahead: Color,
    /// Pace only: slower than the best lap.
    pub behind: Color,
    /// Pace only: the fastest ever in a sector.
    pub fastest: Color,
    /// Text on the pace colours.
    pub on_pace: Color,
    /// A track where there's no pace to show.
    pub track: Color,
    /// The speedometer's top speed mark. No green: beside the orange arc, colour-blind drivers couldn't tell them apart.
    pub top_speed: Color,
    pub shadow: Color,
    pub map: MapColors,
    pub share: CardColors,
}

impl Palette {
    /// Ahead of what it's against or behind it, or neither.
    pub fn gap(&self, d: TimeDelta) -> Color {
        match side(d) {
            Ordering::Less => self.ahead,
            Ordering::Equal => self.fg,
            Ordering::Greater => self.behind,
        }
    }

    pub fn pace(&self, pace: Pace) -> Color {
        match pace {
            Pace::Fastest => self.fastest,
            Pace::Ahead => self.ahead,
            Pace::Behind => self.behind,
        }
    }
}

/// What's drawn over map imagery, the same in both appearances.
pub struct MapColors {
    /// Under the track, and the part of a replay still ahead.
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
/// `ACCENT` for words on dark.
const ORANGE: Color = rgb(0xfb7a2e);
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
const LIGHT_LINE: Color = rgb(0xe7e5e4);
/// The dark background, and text on what's bright.
const NIGHT: Color = rgb(0x0c0a09);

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
    CardColors { bg: rgb(0x111317), pill: DARK_LINE, muted: DIM, fg: PAPER, accent: ORANGE, outline: fade(PAPER, 0.12) };

pub const LIGHT: Palette = Palette {
    bg: PAPER,
    fg: INK,
    muted: rgb(0x6b645f),
    line: LIGHT_LINE,
    card: WHITE,
    accent: ACCENT,
    accent_ink: rgb(0xc2410c),
    on_accent: NIGHT,
    stop: RED,
    on_stop: WHITE,
    ahead: rgb(0x15803d),
    behind: RED,
    fastest: rgb(0x7e22ce),
    on_pace: WHITE,
    track: rgb(0x44403c),
    top_speed: rgb(0x0e7490),
    shadow: fade(BLACK, 0.2),
    map: MAP,
    share: CARD,
};

pub const DARK: Palette = Palette {
    bg: NIGHT,
    fg: PAPER,
    muted: DIM,
    line: DARK_LINE,
    card: rgb(0x1a1715),
    accent_ink: ORANGE,
    ahead: rgb(0x22c55e),
    behind: rgb(0xf03434),
    fastest: rgb(0xa855f7),
    on_pace: NIGHT,
    track: LIGHT_LINE,
    top_speed: rgb(0x22d3ee),
    ..LIGHT
};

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
/// The height of a main button, and of the others.
pub const MAIN: f32 = 56.0;
pub const SIDE: f32 = 48.0;
/// The smallest side of anything touched.
pub const TOUCH: f32 = 44.0;
/// Content's widest, except maps.
pub const MAX_W: f32 = 480.0;
/// The same of one with two columns.
pub const WIDE: f32 = 1000.0;
pub const ICON: f32 = 24.0;
/// What disabled controls fade to.
pub const DISABLED: f32 = 0.4;

thread_local!(static TEXT_SCALE: Cell<f32> = const { Cell::new(1.0) });

/// The system's font size setting, set by the root view before anything is built.
pub fn set_text_scale(scale: f32) {
    TEXT_SCALE.set(scale);
}

/// Barlow for words; `TITLES` for titles and numbers.
pub const FONTS: &[&[u8]] = &[
    include_bytes!("../assets/fonts/Barlow-Regular.ttf"),
    include_bytes!("../assets/fonts/Barlow-SemiBold.ttf"),
    SHARE_FONT,
    include_bytes!("../assets/fonts/BarlowSemiCondensed-Bold.ttf"),
];
pub const FAMILIES: (&str, &str) = ("Barlow", "ui-monospace");
const TITLES: Family = Family::Named("Barlow Semi Condensed");
/// The share card's.
pub const SHARE_FONT: &[u8] = include_bytes!("../assets/fonts/BarlowSemiCondensed-SemiBold.ttf");

pub fn text_scale() -> f32 {
    TEXT_SCALE.get()
}

/// Words: `size` at `weight` (400 or 600), at the system's text size.
pub fn text_style(size: f32, weight: f32) -> TextStyle {
    let size = size * TEXT_SCALE.get();
    TextStyle::new(size, weight).lh(size * 1.4)
}

/// Digits of one width, so changing numbers don't jitter.
pub fn tabular(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

/// Titles and numbers: `size` at `weight` (600 or 700) whatever the system's text size, on a tight line.
pub fn fixed(size: f32, weight: f32) -> TextStyle {
    tabular(TextStyle::new(size, weight).family(TITLES).lh(size * 1.15))
}

/// `fixed` at the system's text size.
pub fn number(size: f32, weight: f32) -> TextStyle {
    fixed(size * TEXT_SCALE.get(), weight)
}

/// `number`, but no larger than `max`.
pub fn number_to(size: f32, weight: f32, max: f32) -> TextStyle {
    fixed((size * TEXT_SCALE.get()).min(max), weight)
}

pub fn body() -> TextStyle {
    text_style(16.0, 400.0)
}
pub fn small() -> TextStyle {
    text_style(14.0, 400.0)
}
pub fn h1() -> TextStyle {
    number(28.0, 700.0)
}
pub fn h2() -> TextStyle {
    text_style(18.0, 600.0)
}
pub fn h3() -> TextStyle {
    text_style(16.0, 600.0)
}
/// A label above a number.
pub fn label() -> TextStyle {
    text_style(15.0, 600.0)
}
/// An empty state's title.
pub fn strong() -> TextStyle {
    number(24.0, 700.0)
}
pub fn button() -> TextStyle {
    let style = text_style(18.0, 600.0);
    style.lh(style.size * 1.2)
}
/// One of a row of options, and a button that isn't the main one.
pub fn choice() -> TextStyle {
    let style = text_style(16.0, 600.0);
    style.lh(style.size * 1.2)
}
pub fn tab() -> TextStyle {
    text_style(12.0, 400.0)
}
/// `size` until the system's text makes it `max`.
fn capped(size: f32, max: f32, weight: f32) -> TextStyle {
    let size = (size * TEXT_SCALE.get()).min(max);
    TextStyle::new(size, weight).lh(size * 1.4)
}
/// A tab's name. Five of them share the width.
pub fn tab_label(active: bool) -> TextStyle {
    capped(12.0, 15.6, if active { 600.0 } else { 400.0 })
}
/// A chart's numbers, which have the room the drawing leaves them.
pub fn axis() -> TextStyle {
    tabular(capped(10.5, 12.0, 600.0).family(TITLES))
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
        assert_eq!(DARK.fastest.hex(), "#a855f7ff");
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
