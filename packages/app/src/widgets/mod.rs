//! The shared controls. Each takes the palette; handlers are chained on:
//! `button(p, Kind::Primary, t!("start")).on_press(|s: &mut State| ..)`, or `.press_if(enabled, ..)`.

mod dial;
mod gallery;
mod gauge;
pub mod icons;

pub use dial::{SIZE as DIAL, g_dial};
pub use gallery::gallery;
pub use gauge::{Gauge, gauge};
use rune::{
    Align, Color, Cx, El, GridTrack, IntoPressHandler, LineCap, Path, ScrollSpec, Shape, TextEdit, TextStyle, canvas, canvas_with, col, el,
    hairline, row, text, text_input,
};

use crate::{
    state::State,
    theme::{self, BORDER, CLEAR, DISABLED, GAP, MAIN, MAX_W, PAD_X, PAD_Y, Palette, RADIUS, SIDE, SMALL_GAP, TOUCH},
};

/// A screen: a centred column at most `MAX_W` wide, filling the height.
pub fn page() -> El {
    col().w_full().max_w(MAX_W).self_center().grow(1.0).min_h(0.0).px(PAD_X).py(PAD_Y).gap(GAP)
}

/// Whether the window is a phone's on its side, or as wide: what's below each other upright goes side by side.
pub fn wide(cx: &Cx<State>) -> bool {
    cx.window_width() >= 560.0 && cx.window_width() > cx.window_height()
}

/// A `wide` screen's two sides, the first `share` as wide as the second.
pub fn sides(share: f32, first: El, second: El) -> El {
    let side = |e: El, share| e.grow(share).flex_basis(0.0).min_w(0.0).min_h(0.0);
    row().w_full().grow(1.0).min_h(0.0).px(PAD_X).py(12.0).gap(24.0).child(side(first, share)).child(side(second, 1.0))
}

/// The part of a page that scrolls, taking the height left.
pub fn scroll() -> El {
    col().grow(1.0).min_h(0.0).gap(GAP).scroll(ScrollSpec::default())
}

fn words(s: impl Into<String>, style: TextStyle, color: Color) -> El {
    text(s.into()).font(style).color(color).wrap()
}

pub fn h1(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::h1(), p.fg).role("heading")
}

/// The title of a screen come to from another, under `top`.
pub fn title(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::strong(), p.fg).role("heading")
}

pub fn h2(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::h2(), p.fg).role("heading")
}

pub fn h3(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::h3(), p.fg).role("heading")
}

pub fn body(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::body(), p.fg)
}

/// Secondary, smaller.
pub fn small(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::small(), p.muted)
}

/// Secondary, centred.
pub fn note(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::body(), p.muted).align(Align::Center)
}

pub fn error(p: &Palette, s: impl Into<String>) -> El {
    words(s, theme::body(), p.stop).role("alert")
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    /// Ends what's running. Not red but for its mark: beside a lap, a red block means behind.
    Stop,
    /// Deletes or replaces.
    Danger,
    Link,
}

pub fn button(p: &Palette, kind: Kind, label: impl Into<String>) -> El {
    button_with(p, kind, None, label)
}

/// With an icon before its label.
pub fn button_with<'a>(p: &Palette, kind: Kind, d: impl Into<Option<&'a str>>, label: impl Into<String>) -> El {
    let (style, height) = match kind {
        Kind::Primary | Kind::Stop | Kind::Danger => (theme::button(), MAIN),
        Kind::Secondary => (theme::choice(), SIDE),
        Kind::Link => (theme::body(), TOUCH),
    };
    let (fill, border, ink) = match kind {
        Kind::Primary => (p.accent, CLEAR, p.on_accent),
        Kind::Secondary => (CLEAR, p.muted, p.fg),
        Kind::Stop => (p.card, p.muted, p.fg),
        Kind::Danger => (p.stop, CLEAR, p.on_stop),
        Kind::Link => (CLEAR, CLEAR, p.muted),
    };
    let label = label.into();
    row()
        .center()
        .gap(SMALL_GAP)
        .min_h(height)
        .px(if kind == Kind::Link { SMALL_GAP } else { GAP })
        .py(SMALL_GAP)
        .radius(RADIUS)
        .fill(fill)
        .border(1.5, border)
        .role("button")
        .label(label.clone())
        .press_scale(0.97)
        .focus_ring(BORDER, BORDER, p.fg)
        .children(d.into().map(|d| icon(d, 20.0, ink)))
        .children((kind == Kind::Stop).then(|| el().size(16.0, 16.0).shrink_by(0.0).radius(3.0).fill(p.stop)))
        .child(words(label, style, ink).align(Align::Center).shrink())
}

/// An icon to press; `label` says what it does.
pub fn icon_button(p: &Palette, d: &str, label: impl Into<String>) -> El {
    let label = label.into();
    el().center()
        .size(TOUCH, TOUCH)
        .shrink_by(0.0)
        .radius(RADIUS)
        .role("button")
        .label(label)
        .press_scale(0.9)
        .focus_ring(BORDER, 0.0, p.fg)
        .child(icon(d, theme::ICON, p.fg))
}

/// The top of a screen come to from another: back, its `title` and what's `beside`.
pub fn top(p: &Palette, title: El, beside: Option<El>) -> El {
    let back = icon_button(p, icons::LEFT, t!("back")).on_press(|s: &mut State| _ = s.back());
    row()
        .items_center()
        .gap(4.0)
        .ml(-10.0)
        .mr(if beside.is_some() { -10.0 } else { 0.0 })
        .child(back)
        .child(title.shrink())
        .child(el().grow(1.0))
        .children(beside)
}

/// Pressable only while `enabled`, faded and announced as disabled otherwise.
pub trait Press {
    fn press_if<M>(self, enabled: bool, handler: impl IntoPressHandler<M>) -> El;
}

impl Press for El {
    fn press_if<M>(self, enabled: bool, handler: impl IntoPressHandler<M>) -> El {
        match enabled {
            true => self.on_press(handler),
            false => self.disabled(true).focusable(false).opacity(DISABLED),
        }
    }
}

/// Sideways drags on this are its own: they don't swipe to another tab. Up and down still scrolls the page.
/// What has an `on_drag` already is so; add `touch_drag_axis(true)` to let the page scroll under it.
pub trait OwnSwipes {
    fn own_swipes(self) -> El;
}

impl OwnSwipes for El {
    fn own_swipes(self) -> El {
        self.on_drag_any(|_, _| {}).touch_drag_axis(true)
    }
}

/// Side by side, sharing the width equally; those that don't fit, enlarged, go below.
pub fn equal_row(items: impl IntoIterator<Item = El>) -> El {
    row().flex_wrap().gap(SMALL_GAP).children(items.into_iter().map(|item| item.grow(1.0)))
}

/// A divider.
pub fn rule(p: &Palette) -> El {
    hairline(p.line)
}

/// A group under a divider, as Settings'.
pub fn section(p: &Palette) -> El {
    col().gap(SMALL_GAP).child(rule(p).mb(SMALL_GAP))
}

/// Label and value rows: the label muted on the left, the value on the right, below if both don't fit.
pub fn stats(p: &Palette, rows: impl IntoIterator<Item = (String, El)>) -> El {
    col().gap(3.0).children(rows.into_iter().map(|(label, value)| {
        row()
            .flex_wrap()
            .justify_between()
            .items_baseline()
            .gaps(0.0, SMALL_GAP)
            .child(words(label, theme::text_style(15.0, 400.0), p.muted).shrink())
            .child(value.font(theme::number(16.0, 600.0)).color(p.fg))
    }))
}

/// Numbers under their labels, `across` to a line; fewer, enlarged.
pub fn figures(p: &Palette, across: usize, size: f32, items: impl IntoIterator<Item = (String, El)>) -> El {
    let across = ((across as f32 / theme::text_scale().powi(2)).ceil() as usize).clamp(1, across);
    col().gaps(14.0, 10.0).grid_columns(&vec![GridTrack::fr(1.0); across]).children(items.into_iter().map(|(label, value)| {
        let value = value.font(theme::number(size, 600.0)).color(p.fg);
        col().min_w(0.0).gap(2.0).child(small(p, label)).child(value)
    }))
}

/// A bulleted list.
pub fn bullets<I: Into<String>>(p: &Palette, items: impl IntoIterator<Item = I>) -> El {
    col().gap(6.0).children(items.into_iter().map(|item| row().gap(SMALL_GAP).child(body(p, "•")).child(body(p, item).grow(1.0))))
}

/// Rows of an accent icon and its reason.
pub fn reasons<I: Into<String>>(p: &Palette, items: impl IntoIterator<Item = (&'static str, I)>) -> El {
    col().gap(GAP).children(
        items
            .into_iter()
            .map(|(d, reason)| row().gap(GAP).items_start().child(icon(d, 28.0, p.accent_ink)).child(body(p, reason).grow(1.0))),
    )
}

/// A label and its box; press it to toggle.
pub fn checkbox(p: &Palette, label: impl Into<String>, checked: bool) -> El {
    check(p, label, None, checked)
}

/// With what it's `about` under its label.
pub fn check(p: &Palette, label: impl Into<String>, about: Option<El>, checked: bool) -> El {
    let label = label.into();
    let tick = el().size(24.0, 24.0).shrink_by(0.0).radius(6.0).center();
    let tick = match checked {
        true => tick.fill(p.accent).child(icon(icons::CHECK, 18.0, p.on_accent)),
        false => tick.border(BORDER, p.muted),
    };
    row()
        .gap(12.0)
        .items_center()
        .min_h(TOUCH)
        .role("checkbox")
        .label(label.clone())
        .checked(checked)
        .focus_ring(BORDER, BORDER, p.fg)
        .child(col().grow(1.0).min_w(0.0).child(words(label, theme::body(), p.fg)).children(about))
        .child(tick)
}

/// A one-line text field editing what `get` returns; chain `.on_submit`, `.on_input_change`.
pub fn input(p: &Palette, edit: &TextEdit, placeholder: impl Into<String>, get: fn(&mut State) -> &mut TextEdit) -> El {
    let placeholder = placeholder.into();
    text_input(edit, theme::body())
        .single_line()
        .color(p.fg)
        .placeholder(placeholder.clone(), p.muted)
        .label(placeholder)
        .min_h(SIDE)
        .padding(13.0)
        .radius(RADIUS)
        .border(1.5, p.muted)
        .on_edit(get)
        .own_swipes()
}

/// A muted label above its control.
pub fn field(p: &Palette, label: impl Into<String>, control: El) -> El {
    col().gap(4.0).child(words(label, theme::body(), p.muted)).child(control)
}

/// One segment per option, the `chosen` one filled; those that don't fit, enlarged, go below.
pub fn choices<T: Copy + PartialEq + 'static>(
    p: &Palette,
    options: impl IntoIterator<Item = (T, String)>,
    chosen: T,
    on: impl Fn(&mut State, T) + Clone + 'static,
) -> El {
    let segments = options.into_iter().map(|(value, label)| {
        let (on, checked) = (on.clone(), value == chosen);
        let (fill, ink) = if checked { (p.accent, p.on_accent) } else { (CLEAR, p.fg) };
        el().center()
            .grow(1.0)
            .min_h(TOUCH)
            .px(10.0)
            .py(6.0)
            .radius(9.0)
            .fill(fill)
            .role("button")
            .label(label.clone())
            .checked(checked)
            .focus_ring(BORDER, 0.0, p.fg)
            .on_press(move |s: &mut State| on(s, value))
            .child(words(label, theme::choice(), ink).align(Align::Center).shrink())
    });
    row().flex_wrap().gap(4.0).padding(4.0).radius(RADIUS).fill(p.line).children(segments)
}

/// A drop-down, its list opening below it. `on(None)` opens or closes it, `on(Some(i))` picks.
pub fn select(
    p: &Palette,
    options: &[String],
    selected: usize,
    open: bool,
    on: impl Fn(&mut State, Option<usize>) + Clone + 'static,
) -> El {
    let item = |label: &str, pick: Option<usize>| {
        let on = on.clone();
        row()
            .items_center()
            .gap(SMALL_GAP)
            .min_h(TOUCH)
            .px(10.0)
            .role("button")
            .label(label)
            .focus_ring(BORDER, 0.0, p.fg)
            .on_press(move |s: &mut State| on(s, pick))
            .child(words(label, theme::body(), p.fg).grow(1.0))
    };
    let current = options.get(selected).map_or("", String::as_str);
    let head = item(current, None).radius(8.0).border(1.0, p.line).child(icon(icons::CHEVRON, 16.0, p.muted));
    let list = open.then(|| {
        col().radius(8.0).border(1.0, p.line).children(options.iter().enumerate().map(|(i, o)| {
            let row = item(o, Some(i)).checked(i == selected);
            if i == selected { row.fill(p.line) } else { row }
        }))
    });
    col().gap(4.0).child(head).children(list)
}

fn badge(s: impl Into<String>, style: TextStyle, color: Color) -> El {
    el().center().px(10.0).py(3.0).radius(6.0).shrink_by(0.0).child(text(s.into()).font(style).color(color))
}

/// A track's tag.
pub fn tag(p: &Palette, s: impl Into<String>) -> El {
    badge(s, theme::text_style(13.0, 600.0), p.fg).fill(p.line)
}

/// Something to be proud of.
pub fn award(p: &Palette, s: impl Into<String>) -> El {
    badge(s, theme::text_style(13.0, 600.0), p.on_accent).fill(p.accent)
}

fn pressable(p: &Palette, label: String, face: El) -> El {
    el().center().min_h(TOUCH).min_w(TOUCH).role("button").label(label).focus_ring(BORDER, 0.0, p.fg).press_scale(0.95).child(face)
}

/// A pressable tag, e.g. to remove it: give it a `label` saying so.
pub fn chip(p: &Palette, s: impl Into<String>) -> El {
    let s = s.into();
    let face = badge(s.clone(), theme::small(), p.fg).fill(p.line).min_h(36.0).radius(8.0).px(12.0);
    pressable(p, s, face)
}

/// A `chip` for something not there yet, its outline dashed.
pub fn suggestion(p: &Palette, s: impl Into<String>) -> El {
    let (s, ink) = (s.into(), p.muted);
    let face = badge(s.clone(), theme::small(), ink).min_h(36.0).radius(8.0).px(12.0).border(1.5, ink).border_dash(4.0, 3.0);
    pressable(p, s, face)
}

/// `path` stroked in dashes.
pub fn dashes(path: &Path, width: f32, color: Color) -> Shape {
    let (length, mut shape, mut at) = (path.length(), Shape::new(), 0.0);
    while at < length {
        let points: Vec<_> = (0..=4).filter_map(|i| path.sample_at((at + i as f32).min(length))).map(|s| s.point).collect();
        shape = shape.stroke(points, width, color);
        at += 8.0;
    }
    shape
}

/// A box set off from the background, its border accent when `selected`.
pub fn card(p: &Palette, selected: bool) -> El {
    col().px(14.0).py(12.0).radius(16.0).fill(p.card).border(BORDER, if selected { p.accent } else { CLEAR })
}

/// One of a list, under a rule, to press: what's first, a name over what it's `about`, and what's last.
pub fn item(p: &Palette, first: El, name: &str, about: Vec<El>, last: El) -> El {
    let words = col().grow(1.0).min_w(0.0).gap(1.0).child(words(name, theme::h3(), p.fg)).children(about);
    row()
        .gap(12.0)
        .items_center()
        .min_h(68.0)
        .py(SMALL_GAP)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.line)
        .role("button")
        .label(name)
        .press_scale(0.98)
        .focus_ring(BORDER, 0.0, p.fg)
        .child(first)
        .child(words)
        .child(last)
}

/// `item` with an icon, leading somewhere.
pub fn link(p: &Palette, d: &str, name: impl Into<String>, about: impl Into<String>) -> El {
    item(p, icon(d, theme::ICON, p.muted), &name.into(), vec![small(p, about)], icon(icons::FORWARD, 18.0, p.muted))
}

/// One of `icons`, `size` points square.
pub fn icon(d: &str, size: f32, color: Color) -> El {
    let shape = Shape::new().view_box(24.0, 24.0).stroke_svg(d, 2.0 * size / 24.0, LineCap::Round, color);
    canvas(shape).size(size, size).a11y_hidden()
}

/// What goes here while nothing does yet, and the button that changes that.
pub fn empty(p: &Palette, d: &str, title: impl Into<String>, about: impl Into<String>, button: El) -> El {
    let ink = p.line;
    let ring = canvas_with(move |[w, _], _| dashes(&Path::arc([w / 2.0, w / 2.0], w / 2.0 - 1.0, 0.0, std::f32::consts::TAU), 2.0, ink));
    let badge = el().size(96.0, 96.0).center().child(ring.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))).child(icon(d, 40.0, p.muted));
    let content = col().grow(1.0).items_center().justify_center().gap(12.0).px(24.0).child(badge);
    scroll().child(content.child(words(title, theme::strong(), p.fg).align(Align::Center)).child(note(p, about)).child(button))
}

#[cfg(test)]
mod tests {
    use rune::{Cx, Env, Ime, Runtime};

    use super::*;
    use crate::{
        prefs::{Choice, Language, Theme},
        storage::Storage,
    };

    fn view(s: &State, _: &mut Cx<State>) -> El {
        let p = &theme::DARK;
        let off = button(p, Kind::Primary, "off").press_if(false, |s: &mut State| s.onboarded = true);
        col()
            .child(off)
            .child(choices(p, [(Theme::Light, "light".into())], s.theme, State::choose))
            .child(select(p, &["a".into(), "b".into()], 0, true, |s, pick| s.onboarded = pick == Some(1)))
            .child(input(p, s.gallery.as_ref().unwrap(), "name", |s| s.gallery.as_mut().unwrap()))
    }

    #[test]
    fn labels_fit_their_buttons_when_enlarged() {
        fn options<T: Choice>(s: &State) -> El {
            choices(&theme::DARK, T::OPTIONS.iter().map(|&(o, _)| (o, o.label())), T::of(s), State::choose)
        }
        fn view(s: &State, cx: &mut Cx<State>) -> El {
            theme::set_text_scale(cx.system_text_scale());
            crate::i18n::apply(Language::Portuguese, &[""]);
            let buttons = ["Editar pista", "Partilhar"].map(|label| button(&theme::DARK, Kind::Secondary, label));
            page().child(options::<Language>(s)).child(options::<Theme>(s)).child(equal_row(buttons))
        }
        for text_scale in [1.0, 1.3, 1.6, 2.0] {
            let mut rt = Runtime::new(State::new(Storage::memory()), view, (360.0, 640.0), Env::new(true, 1.0));
            rt.set_system_text_scale(text_scale);
            rt.frame(0.0);
            let shown = rt.elements();
            let of = |role| shown.iter().filter(move |e| e.role == role).map(|e| e.rect);
            let buttons: Vec<_> = of("button").collect();
            assert_eq!(buttons.len(), 8);
            for (b, label) in buttons.iter().zip(of("text")) {
                assert!(label[0] >= b[0] + 10.0 && label[0] + label[2] <= b[0] + b[2] - 10.0, "at {text_scale}: {label:?} in {b:?}");
            }
            assert_eq!(buttons[0][1] == buttons[2][1], text_scale == 1.0, "one row at the normal size");
        }
    }

    #[test]
    fn controls_answer_presses_and_typing() {
        let mut state = State::new(Storage::memory());
        state.gallery = Some(TextEdit::default());
        let mut rt = Runtime::new(state, view, (400.0, 600.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.click_by_role("button", "off");
        assert!(!rt.state.onboarded);
        rt.click_by_role("button", "b");
        assert!(rt.state.onboarded);
        rt.click_by_role("button", "light");
        assert_eq!(rt.state.theme, Theme::Light);
        rt.click_by_role("textbox", "name");
        rt.ime(Ime::Commit("Kart".into()));
        rt.frame(0.1);
        assert_eq!(rt.state.gallery.as_ref().unwrap().text, "Kart");
    }
}
