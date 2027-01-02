//! First run: what Traced does, that it is for tracks, then each permission it needs, explained before Android asks.

use std::{
    cell::OnceCell,
    sync::{Arc, LazyLock},
};

use rune::{Cx, El, LiveText, col, el, row, text};
use traced_core::{
    imu::{GForceSnapshot, GPeaks},
    speedometer::SpeedometerSnapshot,
    track::Track,
};

use crate::{
    platform::Permission,
    recorder::Dial,
    scenes::Scene,
    state::State,
    theme::{self, GAP, Palette, RADIUS, SMALL_GAP, theme},
    track_view::track_view,
    tracks::PRESETS,
    widgets::{self, Gauge, Kind, Press, button, g_dial, icon, icons},
};

/// The pages of pictures: each one's title and text.
const SLIDES: usize = 3;
/// The height of a picture.
const ART: f32 = 260.0;

/// A page after the pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ask {
    Safety,
    Location,
    Notifications,
}

/// The safety notice, then each permission still needed.
fn needed(location: Option<Permission>, notifications: bool) -> Vec<Ask> {
    let location = (location == Some(Permission::Denied)).then_some(Ask::Location);
    [Some(Ask::Safety), location, notifications.then_some(Ask::Notifications)].into_iter().flatten().collect()
}

pub struct Ui {
    page: usize,
    /// Settled when the welcome starts, so that granting one doesn't shift the pages.
    asks: OnceCell<Vec<Ask>>,
    /// The system's dialog is up.
    asking: bool,
    dial: Dial,
    gauge: Gauge,
    speed: LiveText,
}

impl Default for Ui {
    fn default() -> Self {
        Self { page: 0, asks: OnceCell::new(), asking: false, dial: Dial::default(), gauge: Gauge::default(), speed: LiveText::new("87") }
    }
}

fn asks(s: &State) -> &[Ask] {
    s.onboarding.asks.get_or_init(|| needed(s.recorder.permission, s.recorder.needs_notifications()))
}

/// The safety notice's reasons, also in Settings.
pub fn safety() -> [(&'static str, String); 3] {
    [(icons::FLAG, t!("safety-track")), (icons::NO_ENTRY, t!("safety-roads")), (icons::SHIELD, t!("safety-responsibility"))]
}

fn advance(s: &mut State) {
    s.onboarding.page += 1;
    if s.onboarding.page == SLIDES + asks(s).len() {
        // For the next time it's shown.
        s.onboarding = Ui::default();
        s.set_onboarded(true);
        // Strict phones next learn to let Traced run in the background.
        s.recorder.guide_on_start();
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let page = s.onboarding.page;
    let asks = asks(s);
    // Scrolls when large text or a small screen leaves too little room.
    let slide = |content: Vec<El>| {
        let content = col().grow(1.0).justify_center().gap(GAP).children(content);
        // Keyed, so each page starts from its top.
        widgets::scroll().key(format!("slide-{page}")).child(content)
    };
    let wide = widgets::wide(cx);
    // `picture` above what it's about and what to press, or beside them.
    let welcome = |picture: El, skip: Option<El>, about: Vec<El>, press: Vec<El>| match wide {
        true => {
            let about = col().gap(12.0).children(skip).child(slide(about)).children(press);
            widgets::sides(1.0, col().justify_center().child(picture), about)
        }
        false => widgets::page().pb(32.0).children(skip).child(slide([picture].into_iter().chain(about).collect())).children(press),
    };
    let heading = |title: String| widgets::h1(p, title).font(theme::number_to(36.0, 700.0, 48.0)).wrap();
    let Some(&ask) = page.checked_sub(SLIDES).and_then(|i| asks.get(i)) else {
        let (title, body) = match page {
            0 => (t!("welcome-speed"), t!("welcome-speed-body")),
            1 => (t!("welcome-laps"), t!("welcome-laps-body")),
            _ => (t!("welcome-editor"), t!("welcome-editor-body")),
        };
        // Skips the pictures, not the permissions.
        let skip = button(p, Kind::Link, t!("skip")).self_end().press_if(true, |s: &mut State| s.onboarding.page = SLIDES);
        let dot = |i| {
            let (width, fill) = if i == page { (24.0, p.accent) } else { (8.0, p.line) };
            el().key(format!("dot-{i}")).size(width, 8.0).radius(4.0).fill(fill)
        };
        let next = if page + 1 == SLIDES { t!("get-started") } else { t!("next") };
        let text = widgets::body(p, body).color(p.muted);
        let dots = row().justify_center().gap(SMALL_GAP).animated_changes().a11y_hidden().children((0..SLIDES).map(dot));
        let next = button(p, Kind::Primary, next).press_if(true, advance);
        return welcome(art(s, p, page), Some(skip), vec![heading(title), text], vec![dots, next]);
    };
    let (badge, title, reasons) = match ask {
        Ask::Safety => (icons::WARNING, t!("safety-title"), safety().to_vec()),
        Ask::Location => (
            icons::PIN,
            t!("location-title"),
            vec![(icons::FLAG, t!("location-laps")), (icons::CLOCK, t!("location-recording")), (icons::PHONE, t!("location-screen-off"))],
        ),
        Ask::Notifications => (
            icons::BELL,
            t!("notifications-title"),
            vec![(icons::PHONE, t!("notifications-recording")), (icons::UNDO, t!("notifications-back"))],
        ),
    };
    let badge = el().size(72.0, 72.0).radius(16.0).center().fill(p.accent).child(icon(badge, 36.0, p.on_accent));
    let go = if ask == Ask::Safety { t!("understand") } else { t!("continue") };
    let free = !s.onboarding.asking;
    let go = button(p, Kind::Primary, go).press_if(free, move |s: &mut State| request(s, ask));
    // The notice can't be skipped, only acknowledged.
    let skip = (ask != Ask::Safety).then(|| button(p, Kind::Link, t!("guide-skip")).press_if(free, advance));
    let press = [go].into_iter().chain(skip).collect();
    let (title, reasons) = (heading(title), widgets::reasons(p, reasons));
    match wide {
        true => welcome(col().gap(GAP).child(badge).child(title), None, vec![reasons], press),
        false => welcome(badge, None, vec![title, reasons], press),
    }
}

/// Asks Android, then moves on whatever the answer.
fn request(s: &mut State, ask: Ask) {
    let answered = |s: &mut State| {
        s.onboarding.asking = false;
        advance(s);
    };
    s.onboarding.asking = ask != Ask::Safety;
    match ask {
        Ask::Safety => advance(s),
        Ask::Location => s.request_location(answered),
        Ask::Notifications => s.request_notifications(answered),
    }
}

/// A page's picture, from the app's own pieces: the speedometer, a lap ahead of the best, then a bundled track.
fn art(s: &State, p: &'static Palette, page: usize) -> El {
    // Kept, so their lines are worked out once.
    static TRACKS: LazyLock<Vec<Arc<Track>>> =
        LazyLock::new(|| PRESETS.iter().map(|p| Arc::new(p.track.clone().build().expect("bundled track"))).collect());
    let map = |i: usize, colors, height| track_view(p, &TRACKS[i], colors, |shape, _| shape).w_full().h(height);
    let art = col().min_h(ART).justify_center().gap(SMALL_GAP);
    match page {
        0 => {
            let (peaks, ui) = (GPeaks { braking: 0.8, accelerating: 0.4, left: 0.6, right: 0.7 }, &s.onboarding);
            ui.dial.show(GForceSnapshot { lateral_g: 0.5, longitudinal_g: -0.3, aligned: true, peaks });
            // 87 and 103 in either unit.
            let ms = |shown: f64| (shown / s.units.per_ms()) as f32;
            let speed = SpeedometerSnapshot { current_speed_ms: ms(87.0), top_speed_ms: ms(103.0), ..Default::default() };
            ui.gauge.show(speed, s.units);
            let gauge = widgets::gauge(p, Some((&ui.gauge, speed, &ui.speed)), s.units, 210.0);
            art.child(row().flex_wrap().items_center().justify_center().gap(GAP).child(gauge).child(g_dial(
                p,
                &ui.dial,
                true,
                widgets::DIAL,
            )))
        }
        1 => {
            let number = |size, value: &str| text(value.to_string()).font(theme::number_to(size, 700.0, size + 4.0)).color(p.on_pace);
            let band = row().justify_between().items_center().gap(SMALL_GAP).px(GAP).py(SMALL_GAP).radius(RADIUS).fill(p.ahead);
            let band = band.child(number(40.0, "0:34.3")).child(number(56.0, "−0.51"));
            art.child(map(0, vec![p.fastest, p.track, p.muted], ART - 56.0)).child(band)
        }
        _ => art.child(map(1, Vec::new(), ART)),
    }
}

/// The welcome on `page`, with every permission still to ask.
fn on(s: &mut State, page: usize) {
    s.onboarded = false;
    s.onboarding = Ui { page, asks: needed(Some(Permission::Denied), true).into(), ..Ui::default() };
}

pub const SCENES: &[Scene] = &[
    ("welcome", |s| on(s, 0)),
    ("welcome-laps", |s| on(s, 1)),
    ("welcome-editor", |s| on(s, 2)),
    ("welcome-safety", |s| on(s, 3)),
    ("welcome-location", |s| on(s, 4)),
    ("welcome-notifications", |s| on(s, 5)),
];

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use super::*;
    use crate::test;

    fn welcome(size: (f32, f32), location: Option<Permission>, notifications: bool) -> Runtime<State> {
        let mut rt = test::app_at(size, true);
        rt.state.onboarded = false;
        rt.state.onboarding.asks = needed(location, notifications).into();
        rt.frame(0.0);
        rt
    }

    /// The heading showing.
    fn title(rt: &Runtime<State>) -> String {
        rt.elements().into_iter().find(|e| e.role == "heading").and_then(|e| e.text.or(e.label)).unwrap_or_default()
    }

    const PICTURES: [&str; 3] = ["Speedometer, anywhere", "Lap timer", "Any track, your way"];

    #[test]
    fn each_permission_is_asked_only_if_still_needed() {
        use Permission::*;
        for location in [None, Some(Granted), Some(Denied), Some(Blocked)] {
            for notifications in [false, true] {
                // Moving on by answering, and by "Not now".
                for answer in [true, false] {
                    let mut rt = welcome((412.0, 915.0), location, notifications);
                    for (picture, next) in PICTURES.into_iter().zip(["Next", "Next", "Get started"]) {
                        assert_eq!(title(&rt), picture);
                        rt.click_by_role("button", next);
                    }
                    assert_eq!(title(&rt), "Track use only");
                    assert!(!rt.elements().iter().any(|e| e.label.as_deref() == Some("Not now")), "not to be skipped");
                    rt.click_by_role("button", "I understand");
                    let asked = [
                        (location == Some(Denied)).then_some("Traced needs your location"),
                        notifications.then_some("Know it's still recording"),
                    ];
                    for page in asked.into_iter().flatten() {
                        assert_eq!(title(&rt), page, "{location:?} {notifications}");
                        assert!(!rt.state.onboarded);
                        let from = rt.state.onboarding.page;
                        rt.click_by_role("button", if answer { "Continue" } else { "Not now" });
                        test::until(&mut rt, |s| s.onboarded || s.onboarding.page == from + 1);
                    }
                    assert!(rt.state.onboarded, "{location:?} {notifications}");
                    assert_eq!(rt.state.storage.setting("onboarded").as_deref(), Some("1"));
                }
            }
        }
    }

    #[test]
    fn skip_jumps_the_pictures_to_the_notice() {
        let mut rt = welcome((412.0, 915.0), Some(Permission::Denied), true);
        rt.click_by_role("button", "Skip");
        assert_eq!((title(&rt).as_str(), rt.state.onboarding.page), ("Track use only", SLIDES));
    }

    #[test]
    fn a_permission_is_asked_once() {
        let mut rt = welcome((412.0, 915.0), Some(Permission::Denied), true);
        // As while Android's dialog is up, with no answer on its way to end it.
        (rt.state.onboarding.page, rt.state.onboarding.asking) = (SLIDES + 1, true);
        rt.invalidate();
        rt.frame(0.1);
        assert!(rt.elements().into_iter().filter(|e| e.role == "button").map(|b| b.disabled).eq([true, true]));
    }

    #[test]
    fn an_answer_moves_on_one_page() {
        let mut rt = welcome((412.0, 915.0), Some(Permission::Denied), true);
        rt.state.onboarding.page = SLIDES + 1;
        request(&mut rt.state, Ask::Location);
        // The answer only comes in with a frame.
        assert!(rt.state.onboarding.asking);
        test::until(&mut rt, |s| !s.onboarding.asking);
        assert_eq!(rt.state.onboarding.page, SLIDES + 2);
    }

    #[test]
    fn what_is_needed_is_settled_when_the_welcome_starts() {
        let mut rt = test::app();
        rt.state.onboarded = false;
        rt.state.recorder.permission = Some(Permission::Denied);
        rt.frame(0.0);
        rt.state.recorder.permission = Some(Permission::Granted);
        assert_eq!(asks(&rt.state), [Ask::Safety, Ask::Location]);
    }

    #[test]
    fn a_small_screen_with_large_text_keeps_the_buttons_in_view() {
        for page in 0..6 {
            let mut rt = welcome((360.0, 640.0), Some(Permission::Denied), true);
            rt.set_system_text_scale(2.0);
            rt.state.onboarding.page = page;
            rt.invalidate();
            rt.frame(1.0);
            for button in rt.elements().into_iter().filter(|e| e.role == "button") {
                let [x, y, w, h] = button.rect;
                assert!(x >= 0.0 && y >= 0.0 && x + w <= 360.0 && y + h <= 640.0, "page {page}: {:?} {:?}", button.label, button.rect);
            }
        }
    }
}
