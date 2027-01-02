//! What surrounds the screens: the tab bar, the bars above, swipes from tab to tab, and the insets.
//! The welcome and the guide come before them all.

use std::time::Duration;

use rune::{Align, Curve, Cx, Drag, Easing, El, Live, Phase, Tween, Tx, col, el, row, text};

use super::*;
use crate::{
    bg,
    scenes::Scene,
    state::{Route, State},
    theme::{self, ICON, Palette, theme},
    update::Release,
    widgets::{self, icon, icons},
};

/// The tabs' own screens, in the bar's order.
const TABS: [Route; 5] = [Route::History, Route::Tracks, Route::Speed, Route::Import, Route::Settings];
/// How long a swiped screen takes to leave, and the next to come in.
const OUT: Duration = Duration::from_millis(150);
const IN: Duration = Duration::from_millis(200);

pub struct Ui {
    /// How far a finger has the screen, and how opaque that leaves it.
    drag: (Live<[f32; 2]>, Live<f32>),
    /// The last swiped-in screen, coming in.
    enter: Tween<[f32; 2]>,
    /// The update bar was followed.
    seen_update: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self { drag: (Live::new([0.0; 2]), Live::new(1.0)), enter: Tween::linear([0.0; 2], [0.0; 2], IN), seen_update: false }
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let screen = if !s.onboarded {
        onboarding::view(s, cx)
    } else if s.recorder.guide.is_some() {
        guide::view(s, cx)
    } else {
        match *s.route() {
            Route::History => history::view(s, cx),
            Route::SavedResults(_) => saved_results::view(s, cx),
            Route::Laps(_) => laps::view(s, cx),
            Route::Speed => speed::view(s, cx),
            Route::Tracks => tracks::view(s, cx),
            Route::ShareTrack(_) => share::view(s, cx),
            Route::Import => import::view(s, cx),
            Route::NewTrack | Route::EditTrack(_) => editor::view(s, cx),
            Route::RecordTrack => capture::view(s, cx),
            Route::Results => results::view(s, cx),
            Route::Settings => settings::view(s, cx),
            Route::Live => live::view(s, cx),
        }
    };
    around(s, cx, screen)
}

fn around(s: &State, cx: &mut Cx<State>, screen: El) -> El {
    let (p, route) = (theme(s, cx), *s.route());
    let [top, right, bottom, left] = cx.safe_area();
    let keyboard = cx.keyboard_inset();
    let bare = !s.onboarded || route == Route::Live;
    let ((at, opacity), glide) = (&s.shell.drag, Curve::tween(IN.as_secs_f32(), Easing::EASE_OUT));
    // Keyed, or the bar appearing above would make it another element: its focus and scroll lost.
    let mut slid = col().key("screen").grow(1.0).min_h(0.0).live_offset(at.smooth_with(glide)).live_opacity(opacity.smooth_with(glide));
    if !bare && s.recorder.guide.is_none() && TABS.contains(&route) {
        slid = slid.on_drag(swipe).claims_drag_axis(true).touch_drag_axis(true);
    }
    let wide = widgets::wide(cx);
    // Keyed, or what one screen has would turn into what the next does.
    let screen = col().key(format!("{route:?}")).grow(1.0).min_h(0.0).child(screen);
    let screen = slid.child(col().grow(1.0).min_h(0.0).live_offset(&s.shell.enter).child(screen));
    let shell = col().grow(1.0).min_h(0.0);
    // Nothing moves by itself while driving.
    let shell = if route == Route::Live { shell.instant_changes() } else { shell };
    shell
        .pt(top)
        .pr(right)
        .pb(bottom.max(keyboard))
        .pl(left)
        // Turning the phone moves the tabs alone: rebuilt, a screen would start over what it does once shown.
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .children((!bare && wide).then(|| tabs(p, route, true).key("rail")))
                .child(col().key("main").grow(1.0).min_w(0.0).children((!bare).then(|| bar(s, p, route)).flatten()).child(screen)),
        )
        // The keyboard takes its place.
        .children((!bare && !wide && keyboard == 0.0).then(|| tabs(p, route, false)))
}

/// The way back to a running recording or replay, or else to a newer release, until it's followed.
fn bar(s: &State, p: &Palette, route: Route) -> Option<El> {
    let (label, fill, ink, to) = if s.recorder.replaying().is_some() {
        (t!("back-to-replay"), p.stop, p.on_stop, Route::Live)
    } else if s.recorder.recording() {
        (t!("back-to-live"), p.stop, p.on_stop, Route::Live)
    } else {
        let Release { version, .. } =
            s.releases.as_ref()?.as_ref().ok()?.first().filter(|_| !s.shell.seen_update && route != Route::Settings)?;
        (t!("update-available", version: version.clone()), p.accent, p.on_accent, Route::Settings)
    };
    let words = text(label.clone()).font(theme::h3()).color(ink).wrap().align(Align::Center).shrink();
    Some(el().center().padding(10.0).fill(fill).role("button").label(label).child(words).on_press(move |s: &mut State| {
        s.shell.seen_update |= to == Route::Settings;
        s.push(to);
    }))
}

/// Along the bottom, or down the left of a `wide` screen.
fn tabs(p: &Palette, route: Route, wide: bool) -> El {
    let tab = |(to, d, label): (Route, &str, String)| {
        let active = route.tab() == Some(to);
        let glyph = if active {
            // Raised out of the bar, over the screen.
            let [x, y] = if wide { [-5.0, -16.0] } else { [-16.0, -32.0] };
            let raised = el().size(56.0, 56.0).radius(28.0).center().fill(p.accent).shadow(2.0, 8.0, p.shadow);
            el().size(ICON, ICON).child(raised.child(icon(d, 28.0, p.on_stop)).pin(Some(x), Some(y), None, None))
        } else {
            icon(d, ICON, p.muted)
        };
        let words = text(label.clone()).font(theme::tab_label(active)).color(if active { p.accent_ink } else { p.muted });
        let [above, below] = if wide { [0.0; 2] } else { [8.0, 12.0] };
        col()
            .grow(1.0)
            .flex_basis(0.0)
            .items_center()
            .justify_center()
            .gap(2.0)
            .pt(above)
            .pb(below)
            .child(glyph)
            // Beside the circle there's no room for it.
            .children((!wide || !active).then_some(words))
            .role("tab")
            .label(label)
            .a11y_selected(active)
            .on_press(move |s: &mut State| s.push(to))
    };
    let tabs = [
        (Route::History, icons::HISTORY, t!("tab-history")),
        (Route::Tracks, icons::FLAG, t!("tab-tracks")),
        (Route::Speed, icons::SPEEDO, t!("tab-speed")),
        (Route::Import, icons::PENCIL, t!("tab-editor")),
        (Route::Settings, icons::SLIDERS, t!("tab-settings")),
    ];
    let list = if wide { col().w(68.0).py(10.0) } else { row() };
    let line = if wide { el().w(1.0) } else { el().h(1.0) }.fill(p.line);
    let (list, bar) = (list.role("tablist").children(tabs.map(tab)), if wide { row().shrink_by(0.0) } else { col() });
    // The circle is over the line and the screen.
    if wide { bar.child(list.paint_order(1)).child(line).paint_order(1) } else { bar.child(line).child(list) }
}

/// The screen moves with the finger; let go far enough, it slides out and the next tab in.
/// Past the first and last tab it only gives a little.
fn swipe(s: &mut State, d: &mut Drag, tx: &mut Tx) {
    tx.live_only();
    let (from, width) = (*s.route(), d.w);
    let step = if d.dx < 0.0 { 1 } else { -1 };
    let next = TABS.iter().position(|t| *t == from).and_then(|i| TABS.get(i.checked_add_signed(step)?)).copied();
    let faded = |x: f32| 1.0 - (x.abs() / width).min(1.0) / 2.0;
    let (at, opacity) = &s.shell.drag;
    match (d.phase, next) {
        (Phase::Down, _) => {}
        (Phase::Move, _) => {
            let x = if next.is_some() { d.dx } else { d.dx / 5.0 };
            at.snap([x, 0.0]);
            opacity.snap(faded(x));
        }
        (Phase::Up, Some(next)) if !d.cancelled() && d.dx.abs() > (width / 4.0).min(80.0) => {
            let out = -(step as f32) * width;
            at.set([out, 0.0]);
            opacity.set(faded(out));
            bg::run(async { tokio::time::sleep(OUT).await }, move |s, ()| {
                s.shell.drag = Ui::default().drag;
                // Unless it went elsewhere meanwhile.
                if *s.route() == from {
                    s.shell.enter = Tween::linear([-out / 3.0, 0.0], [0.0; 2], IN);
                    s.push(next);
                }
            });
        }
        (Phase::Up, _) => {
            at.set([0.0; 2]);
            opacity.set(1.0);
        }
    }
}

pub const SCENES: &[Scene] = &[
    ("shell-update", |s| {
        s.show(Route::Tracks);
        s.releases = Some(Ok(vec![Release { version: "0.10.0".into(), changes: Vec::new(), url: String::new() }]));
    }),
    ("shell-recording", |s| {
        live::timed(s);
        s.show(Route::History);
    }),
];

#[cfg(test)]
mod tests {
    use rune::{Ime, Key, Runtime, TextEdit, TouchPhase};
    use uuid::Uuid;

    use super::*;
    use crate::{storage::Storage, test, widgets};

    /// A finger from `from` by `by`, let go at once or held.
    fn drag<S: 'static>(rt: &mut Runtime<S>, t: f64, (x, y): (f32, f32), (dx, dy): (f32, f32), end: bool) {
        rt.touch(1, TouchPhase::Started, x, y, t);
        rt.frame(t);
        for i in 1..=5 {
            let (k, t) = (i as f32 / 5.0, t + f64::from(i) * 0.016);
            rt.touch(1, TouchPhase::Moved, x + dx * k, y + dy * k, t);
            rt.frame(t);
        }
        if end {
            rt.touch(1, TouchPhase::Ended, x + dx, y + dy, t + 0.1);
            rt.frame(t + 0.1);
        }
    }

    const MIDDLE: (f32, f32) = (206.0, 500.0);

    /// Where the title is, and how opaque.
    fn title(rt: &Runtime<State>) -> (f32, f32) {
        let title = rt.elements().into_iter().find(|e| e.role == "heading").unwrap();
        (title.rect[0], title.opacity)
    }

    #[test]
    fn swiping_goes_through_the_tabs() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        rt.frame(0.0);
        for (i, tab) in TABS.into_iter().enumerate().skip(1) {
            drag(&mut rt, i as f64 * 10.0, MIDDLE, (-120.0, 0.0), true);
            test::until(&mut rt, |s| *s.route() == tab);
        }
        drag(&mut rt, 60.0, MIDDLE, (120.0, 0.0), true);
        test::until(&mut rt, |s| *s.route() == Route::Import);
    }

    #[test]
    fn on_its_side_the_tabs_go_down_the_left() {
        let mut rt = test::app_at((792.0, 360.0), true);
        rt.set_safe_area([24.0, 0.0, 16.0, 40.0]);
        rt.state.show(Route::Speed);
        for (tab, route) in ["History", "Tracks", "Speed", "Editor", "Settings"].into_iter().zip(TABS) {
            rt.frame(0.0);
            rt.click_by_role("tab", tab);
            assert_eq!(*rt.state.route(), route);
            rt.frame(1.0);
            let all = rt.elements();
            for [x, y, w, h] in all.iter().filter(|e| e.role == "tab").map(|e| e.rect) {
                assert!(x >= 40.0 && x + w <= 110.0 && y >= 24.0 && y + h <= 344.0, "{tab}: {x} {y} {w} {h}");
            }
            assert!(all.iter().filter(|e| e.role == "heading").all(|e| e.rect[0] >= 110.0), "{tab}");
        }
        // The camera's on the other side.
        rt.set_safe_area([24.0, 40.0, 16.0, 0.0]);
        rt.frame(2.0);
        assert!(rt.elements().iter().filter(|e| e.role == "tab").all(|e| e.rect[0] < 1.0));
        rt.state.show(Route::Live);
        rt.invalidate();
        // They fade out.
        (0..60).for_each(|i| _ = rt.frame(3.0 + f64::from(i) / 60.0));
        assert!(!rt.elements().iter().any(|e| e.role == "tab"));
    }

    #[test]
    fn the_screen_follows_the_finger_and_comes_back() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        rt.frame(0.0);
        let (x, _) = title(&rt);
        let commits = rt.stats.commits;
        rt.check_live_only(false);
        drag(&mut rt, 1.0, MIDDLE, (-60.0, 0.0), false);
        let (dragged, opacity) = title(&rt);
        assert!((x - 60.0 - dragged).abs() < 1.0 && opacity < 0.95, "{dragged} {opacity}");
        assert_eq!(rt.stats.commits, commits, "no rebuild while dragging");
        rt.touch(1, TouchPhase::Ended, 146.0, 500.0, 1.2);
        for i in 0..30 {
            rt.frame(1.2 + f64::from(i) * 0.016);
        }
        assert_eq!((title(&rt), *rt.state.route()), ((x, 1.0), Route::History), "not far enough");
        // Nothing before the first tab.
        drag(&mut rt, 3.0, MIDDLE, (200.0, 0.0), false);
        assert!((title(&rt).0 - x - 40.0).abs() < 1.0);
        rt.touch(1, TouchPhase::Ended, 406.0, 500.0, 3.2);
        rt.frame(3.2);
        assert_eq!(*rt.state.route(), Route::History);
    }

    #[test]
    fn only_a_tabs_own_screen_swipes_and_only_sideways() {
        let mut rt = test::app();
        let still = |rt: &mut Runtime<State>, by| {
            let from = *rt.state.route();
            rt.frame(0.0);
            drag(rt, 1.0, MIDDLE, by, true);
            std::thread::sleep(OUT * 2);
            rt.frame(2.0);
            assert_eq!(*rt.state.route(), from);
        };
        rt.state.show(Route::Tracks);
        still(&mut rt, (-20.0, 200.0));
        rt.state.show(Route::ShareTrack(Uuid::nil()));
        still(&mut rt, (-200.0, 0.0));
        rt.state.show(Route::Live);
        still(&mut rt, (-200.0, 0.0));
    }

    /// The shell's handler over a field, a map-like canvas and a button.
    #[test]
    fn fields_and_maps_keep_their_swipes_and_buttons_give_them_up() {
        fn view(s: &State, cx: &mut Cx<State>) -> El {
            let p = theme(s, cx);
            let field = widgets::input(p, s.gallery.as_ref().unwrap(), "name", |s| s.gallery.as_mut().unwrap());
            let map = el().h(100.0).on_drag(|s: &mut State, d: &mut Drag, _| s.onboarded |= d.phase == Phase::Move);
            let button = widgets::button(p, widgets::Kind::Primary, "go").on_press(|s: &mut State| s.nav.push(Route::Live));
            let page = col().h_full().child(field.h(100.0)).child(map).child(button.h(100.0));
            page.on_drag(swipe).claims_drag_axis(true).touch_drag_axis(true)
        }
        let mut state = State::new(Storage::memory());
        state.gallery = Some(TextEdit::default());
        let mut rt = Runtime::new(state, view, (412.0, 400.0), rune::Env::new(true, 1.0));
        rt.poll = Some(|s, _, _| bg::drain(s));
        rt.frame(0.0);
        for y in [50.0, 150.0] {
            drag(&mut rt, f64::from(y), (300.0, y), (-200.0, 0.0), true);
            std::thread::sleep(OUT * 2);
            rt.frame(f64::from(y) + 1.0);
            assert_eq!(*rt.state.route(), Route::Speed, "at {y}");
        }
        assert!(rt.state.onboarded, "the map was dragged");
        drag(&mut rt, 200.0, (300.0, 50.0), (0.0, 0.0), true);
        rt.ime(Ime::Commit("Kart".into()));
        rt.frame(201.0);
        assert_eq!(rt.state.gallery.as_ref().unwrap().text, "Kart", "a tap still types");
        drag(&mut rt, 300.0, (300.0, 250.0), (-200.0, 0.0), true);
        test::until(&mut rt, |s| *s.route() == Route::Import);
    }

    #[test]
    fn the_bar_wraps_when_enlarged() {
        for (_, scene) in SCENES {
            for language in ["en", "pt-PT"] {
                for scale in [1.0, 1.3, 1.5, 2.0] {
                    let mut rt = test::app_at((360.0, 640.0), true);
                    scene(&mut rt.state);
                    rt.set_languages([language]);
                    rt.set_system_text_scale(scale);
                    rt.frame(0.0);
                    let all = rt.elements();
                    let bar = all.iter().position(|e| e.role == "button").unwrap();
                    let ([x, y, w, h], words) = (all[bar].rect, all.iter().find(|e| e.parent == Some(bar)).unwrap());
                    let ([tx, ty, tw, th], [_, needed]) = (words.rect, words.text_size.unwrap());
                    assert_eq!((x, y, w), (0.0, 0.0, 360.0));
                    assert!(tx >= 9.5 && tx + tw <= 350.5 && ty >= 9.5 && ty + th <= h - 9.5, "{language} {scale}: {:?}", words.rect);
                    assert!(needed <= th + 0.5 && !words.text_cut, "{needed} {th}");
                }
            }
        }
    }

    #[test]
    fn typing_goes_on_as_the_bar_appears() {
        fn view(s: &State, cx: &mut Cx<State>) -> El {
            let field = widgets::input(theme(s, cx), s.gallery.as_ref().unwrap(), "name", |s| s.gallery.as_mut().unwrap());
            around(s, cx, field)
        }
        let mut state = State::new(Storage::memory());
        state.show(Route::Tracks);
        state.gallery = Some(TextEdit::default());
        let mut rt = Runtime::new(state, view, (412.0, 915.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        drag(&mut rt, 1.0, (200.0, 20.0), (0.0, 0.0), true);
        for (t, typed) in [(2.0, "Kart"), (3.0, "ing")] {
            rt.ime(Ime::Commit(typed.into()));
            rt.state.releases = Some(Ok(vec![Release { version: "0.10.0".into(), changes: Vec::new(), url: String::new() }]));
            rt.invalidate();
            rt.frame(t);
        }
        assert!(rt.elements().iter().any(|e| e.label.as_ref().is_some_and(|l| l.contains("0.10.0"))));
        assert_eq!(rt.state.gallery.as_ref().unwrap().text, "Karting");
    }

    #[test]
    fn tab_labels_stay_apart_when_enlarged() {
        for text_scale in [1.0, 1.3, 2.0] {
            let mut rt = test::app_at((360.0, 640.0), true);
            rt.set_languages(["pt-PT"]);
            rt.set_system_text_scale(text_scale);
            rt.state.show(Route::Tracks);
            rt.frame(0.0);
            let names = ["Histórico", "Pistas", "Velocidade", "Editor", "Definições"];
            let labels: Vec<_> = rt.elements().into_iter().filter(|e| e.text.as_deref().is_some_and(|t| names.contains(&t))).collect();
            let labels: Vec<_> = labels.iter().map(|e| e.rect).filter(|r| r[1] > 500.0).collect();
            assert_eq!(labels.len(), 5);
            assert!(labels.is_sorted_by(|a, b| a[0] + a[2] + 4.0 <= b[0]), "at {text_scale}: {labels:?}");
            assert!(labels[0][0] >= 0.0 && labels[4][0] + labels[4][2] <= 360.0, "at {text_scale}: {labels:?}");
        }
    }

    #[test]
    fn tabs_and_back() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        rt.frame(0.0);
        rt.click_by_role("tab", "History");
        assert_eq!(*rt.state.route(), Route::History);
        let id = Uuid::nil();
        use Route::*;
        for route in [SavedResults(id), Tracks, ShareTrack(id), Import, NewTrack, RecordTrack, EditTrack(id), Results, Settings, Live] {
            rt.state.push(route);
            rt.frame(1.0);
            rt.key(Key::Escape.into());
            rt.frame(1.1);
            assert_eq!(*rt.state.route(), History, "back from {route:?}");
        }
        for _ in 0..2 {
            rt.key(Key::Escape.into());
            rt.frame(1.2);
            assert_eq!(*rt.state.route(), Speed);
        }
    }

    #[test]
    fn the_bar_goes_back_to_live_or_to_the_update_once() {
        let mut rt = test::app();
        SCENES[0].1(&mut rt.state);
        rt.click_by_role("button", "Version 0.10.0 is available · update");
        assert_eq!(*rt.state.route(), Route::Settings);
        rt.state.back();
        rt.invalidate();
        rt.frame(1.0);
        assert!(!rt.elements().iter().any(|e| e.label.as_ref().is_some_and(|l| l.contains("0.10.0"))));
        SCENES[1].1(&mut rt.state);
        rt.click_by_role("button", "Recording · back to live");
        assert_eq!(*rt.state.route(), Route::Live);
    }
}
