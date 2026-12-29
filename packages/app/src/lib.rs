//! Traced on Rune: every screen is a function of one `State`.

#[macro_use]
pub mod i18n;
pub mod bg;
pub mod map;
pub mod platform;
pub mod prefs;
pub mod recorder;
pub mod scenes;
pub mod screens;
pub mod share;
pub mod state;
pub mod storage;
pub mod theme;
pub mod track_view;
pub mod tracks;
pub mod units;
pub mod update;
pub mod widgets;

// Free of Dioxus, so shared with the other apps as they are.
#[rustfmt::skip]
#[path = "../../ui/src/draft.rs"]
pub mod draft;
#[rustfmt::skip]
#[path = "../../ui/src/layout.rs"]
pub mod layout;

use rune::{AppSpec, Cx, El, Key, KeyEvent, Tx, Waker, col};

use crate::{state::State, storage::Storage};

/// The whole window.
pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    theme::set_text_scale(cx.system_text_scale());
    i18n::apply(s.language, cx.system_languages());
    if s.shown_in.replace(i18n::lang()) != i18n::lang() {
        s.recorder.show(s.units);
        bg::post().wake(); // `poll` checks for updates in it
    }
    let p = theme::theme(s, cx);
    cx.foreground(p.fg);
    let screen = match s.gallery {
        Some(_) => widgets::gallery(s, p),
        None => screens::shell::view(s, cx),
    };
    col().w_full().h_full().fill(p.bg).child(screen)
}

pub fn spec() -> AppSpec<State> {
    AppSpec {
        scenes: scenes::all(),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::new("Traced", (412.0, 915.0), init, view)
    }
}

/// Tests, and snapshot or script runs (any `--flag`), never touch the user's data, the network or the phone.
fn tooling() -> bool {
    cfg!(test) || std::env::args().any(|a| a.starts_with("--"))
}

fn init() -> State {
    State::new(if tooling() { Storage::memory() } else { Storage::open() })
}

fn setup(s: &mut State, waker: Waker) {
    bg::set_waker(waker);
    if !tooling() {
        s.resume();
    }
}

/// Before each frame: whether anything came in that the view must be rebuilt for.
fn poll(s: &mut State, _now: f64, _tx: &mut Tx) -> bool {
    let arrived = bg::drain(s);
    // On launch, and again when the language changes.
    if s.checked_in != s.shown_in.get() && !tooling() {
        s.check_updates();
    }
    s.recorder.poll(s.units) || arrived
}

/// Android's back arrives as Escape; unhandled, the app goes to the background.
fn on_key(s: &mut State, e: &KeyEvent, _tx: &mut Tx) -> bool {
    e.key == Key::Escape && s.back()
}

pub fn start() {
    rune::App::new(spec())
        .on_focus(|s, focused, _| {
            if focused {
                s.resume();
            }
        })
        .run()
}

rune::android_main!(start);

#[cfg(test)]
pub mod test {
    //! Driving the app without a window, on a store of its own.

    use std::{thread, time::Duration};

    use rune::{Env, Runtime};

    use crate::state::State;

    pub fn app() -> Runtime<State> {
        app_at((412.0, 915.0), true)
    }

    pub fn app_at(size: (f32, f32), dark: bool) -> Runtime<State> {
        rune::App::new(crate::spec()).headless_runtime(size, Env::new(dark, 1.0))
    }

    #[test]
    fn follows_the_system_while_open() {
        let mut rt = app();
        rt.state.show(crate::state::Route::Speed);
        let tab = |rt: &mut Runtime<State>| {
            rt.frame(0.0);
            rt.elements().into_iter().find(|e| e.role == "tab").map(|e| (e.label.unwrap(), e.rect))
        };
        let (label, [_, y, _, h]) = tab(&mut rt).unwrap();
        assert_eq!((label.as_str(), y + h), ("History", 915.0));
        rt.set_languages(["pt-PT"]);
        rt.set_system_text_scale(1.5);
        rt.set_safe_area([30.0, 0.0, 20.0, 0.0]);
        let (label, [_, y, _, taller]) = tab(&mut rt).unwrap();
        assert_eq!((label.as_str(), y + taller, taller > h), ("Histórico", 895.0, true));
        rt.set_keyboard_inset(300.0);
        assert!(tab(&mut rt).is_none(), "the keyboard takes the tabs' place");
    }

    /// Frames until `done`, for work on other threads.
    pub fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
        for i in 0..300 {
            rt.frame(f64::from(i) * 0.016);
            if done(&rt.state) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("still waiting after 3 s");
    }
}
