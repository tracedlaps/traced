//! The shared controls, styled as `main.css`. Each takes the palette; handlers are chained on:
//! `button(p, Kind::Primary, t!("start")).on_press(|s: &mut State| ..)`, or `.press_if(enabled, ..)`.

mod dial;
mod gallery;
pub mod icons;

pub use dial::g_dial;
pub use gallery::gallery;
use rune::{
    Align, Color, El, IntoPressHandler, LineCap, Path, ScrollSpec, Shape, TextEdit, TextStyle, canvas, canvas_with, col, el, hairline, row,
    text, text_input,
};

use crate::{
    state::State,
    theme::{self, BORDER, CLEAR, DISABLED, GAP, MAX_W, PAD_X, PAD_Y, Palette, RADIUS, SMALL_GAP, TOUCH},
};

/// A screen: a centred column at most `MAX_W` wide, filling the height.
pub fn page() -> El {
    col().w_full().max_w(MAX_W).self_center().grow(1.0).min_h(0.0).px(PAD_X).py(PAD_Y).gap(GAP)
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
    Stop,
    Link,
}

pub fn button(p: &Palette, kind: Kind, label: impl Into<String>) -> El {
    match kind {
        Kind::Link => face(p, kind, label.into(), theme::body(), SMALL_GAP),
        _ => face(p, kind, label.into(), theme::button(), GAP),
    }
}

/// A button in another size than its kind's; its label wraps when it doesn't fit.
pub fn face(p: &Palette, kind: Kind, label: String, style: TextStyle, padding: f32) -> El {
    let (fill, border, ink) = match kind {
        Kind::Primary => (p.accent, p.accent, p.on_accent),
        Kind::Secondary => (CLEAR, p.accent, p.accent),
        Kind::Stop => (p.stop, p.stop, p.on_accent),
        Kind::Link => (CLEAR, CLEAR, p.muted),
    };
    // Rune draws a border inside the box, CSS outside the padding: add it back where `main.css` has both.
    let padding = if kind == Kind::Secondary { padding + BORDER } else { padding };
    el().center()
        .min_h(TOUCH)
        .padding(padding)
        .radius(RADIUS)
        .fill(fill)
        .border(BORDER, border)
        .role("button")
        .label(label.clone())
        .press_scale(0.97)
        .focus_ring(BORDER, BORDER, p.fg)
        .child(words(label, style, ink).align(Align::Center).shrink())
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

/// Label and value rows: `dt` muted on the left, `dd` tabular on the right, below if both don't fit.
pub fn stats(p: &Palette, rows: impl IntoIterator<Item = (String, String)>) -> El {
    col().gap(4.0).children(rows.into_iter().map(|(label, value)| {
        row()
            .flex_wrap()
            .gaps(0.0, GAP)
            .child(words(label, theme::body(), p.muted).shrink())
            .child(text(value).font(theme::tabular(theme::body())).color(p.fg).align(Align::End).grow(1.0))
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
            .map(|(d, reason)| row().gap(12.0).items_center().child(icon(d, theme::ICON, p.accent)).child(body(p, reason).grow(1.0))),
    )
}

/// A box and its label; press it to toggle.
pub fn checkbox(p: &Palette, label: impl Into<String>, checked: bool) -> El {
    let label = label.into();
    let tick = el().size(20.0, 20.0).radius(4.0).center();
    let tick = match checked {
        true => tick.fill(p.accent).child(icon(icons::CHECK, 16.0, p.on_accent)),
        false => tick.border(BORDER, p.muted),
    };
    row()
        .gap(SMALL_GAP)
        .items_center()
        .min_h(TOUCH)
        .role("checkbox")
        .label(label.clone())
        .checked(checked)
        .focus_ring(BORDER, BORDER, p.fg)
        .child(tick)
        .child(words(label, theme::body(), p.fg).grow(1.0))
}

/// A one-line text field editing what `get` returns; chain `.on_submit`, `.on_input_change`.
pub fn input(p: &Palette, edit: &TextEdit, placeholder: impl Into<String>, get: fn(&mut State) -> &mut TextEdit) -> El {
    let placeholder = placeholder.into();
    text_input(edit, theme::body())
        .single_line()
        .color(p.fg)
        .placeholder(placeholder.clone(), p.muted)
        .label(placeholder)
        .min_h(TOUCH)
        .padding(12.0 + BORDER)
        .radius(RADIUS)
        .border(BORDER, p.line)
        .on_edit(get)
        .own_swipes()
}

/// A muted label above its control.
pub fn field(p: &Palette, label: impl Into<String>, control: El) -> El {
    col().gap(4.0).child(words(label, theme::body(), p.muted)).child(control)
}

/// One button per option, the `chosen` one filled.
pub fn choices<T: Copy + PartialEq + 'static>(
    p: &Palette,
    options: impl IntoIterator<Item = (T, String)>,
    chosen: T,
    on: impl Fn(&mut State, T) + Clone + 'static,
) -> El {
    equal_row(options.into_iter().map(|(value, label)| {
        let (on, kind) = (on.clone(), if value == chosen { Kind::Primary } else { Kind::Secondary });
        face(p, kind, label, theme::choice(), 10.0).checked(value == chosen).on_press(move |s: &mut State| on(s, value))
    }))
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

fn pill(s: impl Into<String>, style: TextStyle, color: Color) -> El {
    el().center().px(SMALL_GAP).py(1.0).radius(999.0).child(text(s.into()).font(style).color(color))
}

/// A track's tag.
pub fn tag(p: &Palette, s: impl Into<String>) -> El {
    pill(s, theme::tab(), p.muted).fill(p.line)
}

/// A pressable tag, e.g. to remove it: give it a `label` saying so.
pub fn chip(p: &Palette, s: impl Into<String>) -> El {
    let s = s.into();
    let face = pill(s.clone(), theme::small(), p.fg).fill(p.line).px(10.0).py(4.0);
    el().center().min_h(TOUCH).min_w(TOUCH).role("button").label(s).focus_ring(BORDER, 0.0, p.fg).press_scale(0.95).child(face)
}

/// A `chip` for something not there yet, its outline dashed.
pub fn suggestion(p: &Palette, s: impl Into<String>) -> El {
    let (s, ink) = (s.into(), p.muted);
    let outline = canvas_with(move |[w, h], _| {
        let r = h / 2.0;
        let d = format!("M{r} 0.5H{}a{a} {a} 0 0 1 0 {b}H{r}a{a} {a} 0 0 1 0 -{b}Z", w - r, a = r - 0.5, b = h - 1.0);
        dashes(&Path::from_svg(&d), 1.0, ink)
    });
    let face = pill(s.clone(), theme::small(), ink).px(10.0).py(4.0).child(outline.pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)));
    el().center().min_h(TOUCH).min_w(TOUCH).role("button").label(s).focus_ring(BORDER, 0.0, p.fg).press_scale(0.95).child(face)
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

/// A bordered box, its border accent when `selected`.
pub fn card(p: &Palette, selected: bool) -> El {
    col().px(GAP + BORDER).py(12.0 + BORDER).radius(RADIUS).border(BORDER, if selected { p.accent } else { p.line })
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
