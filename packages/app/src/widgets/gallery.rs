//! Every colour and widget in every state, to check a theme: the `theme` scene.

use rune::{El, col, el, row, text};

use super::{Kind, Press, *};
use crate::{prefs::Choice, state::State, theme::Palette, track_view::thumb, units::Units};

pub fn gallery(s: &State, p: &'static Palette) -> El {
    let swatch = |name: &str, color| {
        col().gap(4.0).items_center().w(64.0).child(el().size(48.0, 32.0).radius(6.0).fill(color).border(1.0, p.line)).child(small(p, name))
    };
    let colours = [
        ("bg", p.bg),
        ("fg", p.fg),
        ("muted", p.muted),
        ("line", p.line),
        ("accent", p.accent),
        ("stop", p.stop),
        ("ahead", p.ahead),
        ("behind", p.behind),
        ("fastest", p.fastest),
        ("track", p.track),
        ("top speed", p.top_speed),
        ("card", p.card),
    ];
    let buttons = |enabled: bool| {
        equal_row(
            [
                (Kind::Primary, t!("start")),
                (Kind::Secondary, t!("cancel")),
                (Kind::Stop, t!("stop")),
                (Kind::Danger, t!("delete-track")),
                (Kind::Link, t!("skip")),
            ]
            .map(|(kind, label)| button(p, kind, label).press_if(enabled, |_: &mut State| {})),
        )
    };
    let number = |style, value: &str, color| text(value.to_string()).font(style).color(color);
    let edit = s.gallery.as_ref().expect("shown by the theme scene");
    let options = [t!("no-track"), t!("choose-track")];
    let content = scroll()
        .child(h1(p, t!("theme")))
        .child(row().flex_wrap().gap(8.0).children(colours.map(|(n, c)| swatch(n, c))))
        .child(number(crate::theme::fixed(84.0, 700.0), "87", p.fg))
        .child(
            row()
                .flex_wrap()
                .gap(GAP)
                .items_end()
                .child(number(crate::theme::number(68.0, 700.0), "1:12.8", p.fg))
                .child(number(crate::theme::number(28.0, 600.0), "−0.42", p.ahead))
                .child(number(crate::theme::number(28.0, 600.0), "+1.30", p.behind)),
        )
        .child(gauge(p, None, Units::of(s), 240.0))
        .child(row().gap(GAP).children(s.saved_tracks.iter().map(|t| thumb(p, t))))
        .child(h2(p, t!("backup")))
        .child(body(p, t!("backup-note")))
        .child(small(p, t!("speedometer-idle", unit: Units::of(s).speed_unit())))
        .child(note(p, t!("record-hint")))
        .child(error(p, t!("save-failed")))
        .child(buttons(true))
        .child(buttons(false))
        .child(choices(p, [(0, t!("mode-draw")), (1, t!("mode-gate")), (2, t!("mode-sectors"))], 0, |_, _| {}))
        .child(field(p, t!("name"), input(p, edit, t!("tags-hint"), |s| s.gallery.as_mut().expect("shown by the theme scene"))))
        .child(select(p, &options, 0, true, |_, _| {}))
        .child(checkbox(p, t!("closed-loop"), true).on_press(|_: &mut State| {}))
        .child(checkbox(p, t!("replay-trim"), false).press_if(false, |_: &mut State| {}))
        .child(
            row()
                .flex_wrap()
                .gap(8.0)
                .items_center()
                .child(tag(p, "karting"))
                .child(award(p, t!("pb")))
                .child(chip(p, "trike ×"))
                .child(suggestion(p, "+ speedtrike")),
        )
        .child(card(p, true).child(body(p, "Mondercange ACL Karting")).child(small(p, t!("sector-count", count: 3usize))))
        .child(card(p, false).child(body(p, "Descida de Provisende")).child(small(p, t!("no-recordings"))))
        .child(section(p).child(stats(
            p,
            [(t!("stat-top"), text(Units::of(s).speed(25.6))), (t!("stat-distance"), text(Units::of(s).distance(2100.0)))],
        )))
        .child(bullets(p, [t!("guide-step-settings"), t!("guide-step-battery")]))
        .child(reasons(p, [(icons::FLAG, t!("safety-track")), (icons::SHIELD, t!("safety-responsibility"))]))
        .child(
            row().gap(GAP).children(
                [icons::HISTORY, icons::FLAG, icons::SPEEDO, icons::PENCIL, icons::SLIDERS, icons::PIN, icons::CLOCK, icons::PHONE]
                    .map(|d| icon(d, crate::theme::ICON, p.fg)),
            ),
        )
        .child(
            row().gap(GAP).children(
                [icons::BELL, icons::UNDO, icons::WARNING, icons::NO_ENTRY, icons::SHIELD, icons::CHECK, icons::CHEVRON]
                    .map(|d| icon(d, crate::theme::ICON, p.accent)),
            ),
        )
        .child(el().h(340.0).child(empty(
            p,
            icons::FLAG,
            t!("no-tracks"),
            t!("no-tracks-body"),
            button(p, Kind::Primary, t!("add-track")),
        )));
    page().child(content)
}
