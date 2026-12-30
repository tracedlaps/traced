//! Traced on Rune: every screen is a function of one `State`.

#[macro_use]
pub mod i18n;
pub mod bg;
#[cfg(test)]
mod frames;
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

use rune::{AppSpec, ColorScheme, Cx, El, Key, KeyEvent, Tx, Waker, col};

use crate::{prefs::Theme, state::State, storage::Storage};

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
        fonts: theme::FONTS,
        families: theme::FAMILIES,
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
fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let arrived = bg::drain(s);
    // The system's bars go with the theme, not with the phone's.
    if s.bars.replace(s.theme) != Some(s.theme) {
        tx.set_color_scheme(match s.theme {
            Theme::System => ColorScheme::System,
            Theme::Light => ColorScheme::Light,
            Theme::Dark => ColorScheme::Dark,
        });
    }
    // On launch, and again when the language changes.
    if s.checked_in != s.shown_in.get() && !tooling() {
        s.check_updates();
    }
    // What's running first: the maps follow it.
    let changed = s.recorder.poll(s.units);
    screens::live::poll(s);
    let moved = map::poll(s, now, tx);
    changed || arrived || moved
}

/// Android's back arrives as Escape; unhandled, the app goes to the background.
fn on_key(s: &mut State, e: &KeyEvent, _tx: &mut Tx) -> bool {
    e.key == Key::Escape && s.back()
}

pub fn start() {
    rune::App::new(spec())
        .on_focus(|s, focused, _| {
            if focused && !tooling() {
                s.resume();
            }
        })
        .run()
}

rune::android_main!(start);

#[cfg(test)]
pub mod test {
    //! Driving the app without a window, on a store of its own.

    use std::{cell::RefCell, f64::consts::TAU, sync::Arc, thread, time::Duration};

    use chrono::{TimeDelta, Utc};
    use rune::{AppSpec, ColorScheme, Env, Runtime, TouchPhase, Tx};
    use traced_core::{
        gps::GPSFix,
        recorder::RecordingSummary,
        track::{Track, TrackBuilder, TrackShape, Waypoint},
    };
    use uuid::Uuid;

    use crate::{prefs::Theme, state::State};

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

    /// A loop of some km through `n` points; another shape for each `k`.
    pub fn winding(n: usize, k: usize) -> TrackBuilder {
        let points = (0..n).map(|i| {
            let a = i as f64 / n as f64 * TAU;
            let r = 0.01 * (1.0 + 0.3 * (a * (3 + k % 4) as f64).sin() + 0.05 * (a * 17.0).cos());
            Waypoint::new(6.0 + r * a.cos(), 49.5 + 0.65 * r * a.sin())
        });
        let points: Vec<_> = points.collect();
        let track = Track::builder(format!("Track {k}"), TrackShape::Closed { gate: points[0] }).waypoints(points.iter().copied());
        track.sector_gate_at(points[n / 3]).sector_gate_at(points[2 * n / 3])
    }

    /// Saves a recording of `secs` seconds round `track` at 72 km/h.
    pub fn saved_drive(s: &mut State, track: &Arc<Track>, secs: i64) -> Uuid {
        let from = Utc::now();
        let fixes = (0..secs).map(|i| {
            let at = track.point_at((i as f64 * 20.0).rem_euclid(track.length()));
            GPSFix { latitude: at.y(), longitude: at.x(), speed_ms: 20.0, timestamp: from + TimeDelta::seconds(i), ..Default::default() }
        });
        let (id, mut journal) = s.storage.begin(from, Some(track)).unwrap();
        let fixes: Vec<_> = fixes.inspect(|&fix| journal.on_fix(fix)).collect();
        s.storage.finish(id, &RecordingSummary::replay(from, fixes, Vec::new(), Some(track.clone())));
        s.recordings = s.storage.recordings();
        id
    }

    /// Headless has no bars: this hears what the window would be told.
    #[test]
    fn the_systems_bars_follow_the_theme() {
        thread_local!(static TOLD: RefCell<Vec<ColorScheme>> = const { RefCell::new(Vec::new()) });
        fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
            let rebuild = crate::poll(s, now, tx);
            TOLD.with_borrow_mut(|told| told.extend(tx.cold().and_then(|tx| tx.color_scheme)));
            rebuild
        }
        let spec = AppSpec { poll: Some(poll), ..crate::spec() };
        let mut rt = rune::App::new(spec).headless_runtime((412.0, 915.0), Env::new(true, 1.0));
        for theme in [Theme::System, Theme::System, Theme::Light, Theme::Dark, Theme::System] {
            rt.state.choose(theme);
            rt.frame(0.0);
        }
        use ColorScheme::*;
        assert_eq!(TOLD.take(), [System, Light, Dark, System]);
    }

    /// Frames until `done`, for work on other threads.
    pub fn until(rt: &mut Runtime<State>, done: impl Fn(&State) -> bool) {
        for i in 0..1000 {
            rt.frame(f64::from(i) * 0.016);
            if done(&rt.state) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("still waiting after 10 s");
    }

    /// `check`s each of `all`, four at a time.
    pub fn each<T: Sync>(all: &[T], check: impl Fn(&T) + Sync) {
        thread::scope(|s| {
            for k in 0..4 {
                let check = &check;
                s.spawn(move || all.iter().skip(k).step_by(4).for_each(check));
            }
        });
    }

    /// Whether some text on screen holds `s`.
    pub fn says(rt: &Runtime<State>, s: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.contains(s)))
    }

    /// A finger from `from`, moved `by` over a few frames, then lifted.
    pub fn drag(rt: &mut Runtime<State>, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) {
        for i in 0..=7 {
            let k = i.min(6) as f32 / 6.0;
            let phase = match i {
                0 => TouchPhase::Started,
                7 => TouchPhase::Ended,
                _ => TouchPhase::Moved,
            };
            rt.touch(1, phase, x + dx * k, y + dy * k, rt.clock());
            rt.frame(0.016);
        }
    }
}
