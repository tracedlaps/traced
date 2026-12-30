//! Within Settings: this build's version and, when there are newer ones, an install button and what's new in each.
//! Play builds show only the version: Play does the updating.

use std::cell::Cell;

use rune::{Cx, El, col, el};

use crate::{
    bg, platform,
    scenes::Scene,
    state::{Route, State},
    theme::{ICON, SMALL_GAP, theme},
    update::{self, Release, VERSION},
    widgets::{self, Kind, Press, bullets, button, error, h3, icon, icons},
};

thread_local! {
    /// Not in `Ui`: a download goes on while Settings is left and entered again.
    static INSTALLING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
pub struct Ui {
    /// Why the last install didn't.
    error: Option<String>,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let version = t!("update-version", version: VERSION);
    if cfg!(feature = "play") {
        return widgets::item(p, icon(icons::CHECK, ICON, p.muted), &version, Vec::new(), el()).role("text");
    }
    let newer = s.releases.as_ref().and_then(|r| r.as_ref().ok()?.first());
    let status = match &s.releases {
        None => t!("update-checking"),
        Some(Ok(_)) => newer.map_or_else(|| t!("update-none"), |r| t!("update-available-short", version: r.version.clone())),
        Some(Err(e)) => t!("update-check-failed", error: update::describe(e.clone())),
    };
    let row = widgets::link(p, icons::CHECK, version, status).press_if(s.releases.is_some(), |s: &mut State| s.check_updates());
    let more = match (&s.releases, newer) {
        (Some(Ok(releases)), Some(latest)) => {
            let (release, installing) = (latest.clone(), INSTALLING.get());
            let label = match installing {
                true => t!("update-downloading"),
                false => t!("update-install", version: latest.version.clone()),
            };
            let button = button(p, Kind::Primary, label).press_if(!installing, move |s: &mut State| install(s, release.clone()));
            let new = releases
                .iter()
                .filter(|r| !r.changes.is_empty())
                .flat_map(|r| [h3(p, t!("update-whats-new", version: r.version.clone())).mt(8.0), bullets(p, r.changes.clone())]);
            [button].into_iter().chain(new).collect()
        }
        (Some(Err(_)), _) => vec![button(p, Kind::Secondary, t!("try-again")).press_if(true, |s: &mut State| s.check_updates())],
        _ => Vec::new(),
    };
    col()
        .child(row)
        // A column of its own, so that what comes after keeps its place.
        .child(col().gap(SMALL_GAP).children(more))
        .children(s.updates.error.clone().map(|e| error(p, t!("update-failed", error: update::describe(e))).pt(SMALL_GAP)))
}

fn install(s: &mut State, release: Release) {
    INSTALLING.set(true);
    s.updates.error = None;
    bg::run(update::install(release), |s, installed| {
        INSTALLING.set(false);
        s.updates.error = installed.err();
    });
}

fn releases(s: &mut State, releases: Result<Vec<Release>, String>) {
    s.show(Route::Settings);
    s.releases = Some(releases);
}

fn newer(s: &mut State) {
    let release = |version: &str, changes: &[&str]| Release {
        version: version.into(),
        changes: changes.iter().map(|c| c.to_string()).collect(),
        url: String::new(),
    };
    let new = ["Lap times carry on with the screen off, on phones that used to close the app.", "Share a track as a picture."];
    releases(s, Ok(vec![release("0.10.0", &new), release("0.9.2", &[]), release("0.9.1", &["Fixes a crash on import."])]));
}

pub const SCENES: &[Scene] = &[
    ("update-none", |s| releases(s, Ok(Vec::new()))),
    ("update-failed", |s| releases(s, Err(platform::OFFLINE.into()))),
    ("update-available", newer),
    ("update-downloading", |s| {
        newer(s);
        INSTALLING.set(true);
    }),
    ("update-install-failed", |s| {
        newer(s);
        s.updates.error = Some(platform::OFFLINE.into());
    }),
];

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use super::*;
    use crate::test;

    fn settings(scene: fn(&mut State)) -> Runtime<State> {
        let mut rt = test::app_at((412.0, 2400.0), true);
        scene(&mut rt.state);
        rt.frame(0.0);
        rt
    }

    /// The texts and control labels, top to bottom.
    fn texts(rt: &Runtime<State>) -> Vec<String> {
        rt.elements().into_iter().filter_map(|e| e.text.or(e.label)).collect()
    }

    #[cfg(not(feature = "play"))]
    #[test]
    fn each_state_of_the_check_says_so() {
        for (scene, says) in [
            (SCENES[0].1, "This is the latest version."),
            (SCENES[1].1, "Couldn't check for updates: No internet connection"),
            (SCENES[1].1, "Try again"),
            (SCENES[4].1, "Update failed: No internet connection"),
            (|s: &mut State| s.show(Route::Settings), "Checking for a newer version…"),
        ] {
            assert!(texts(&settings(scene)).iter().any(|t| t == says), "{says}");
        }
    }

    #[cfg(not(feature = "play"))]
    #[test]
    fn newer_releases_are_listed_and_installed_once() {
        let mut rt = settings(newer);
        let shown = texts(&rt);
        let at = |what: &str| shown.iter().position(|t| t.contains(what));
        assert!(at("Install version 0.10.0") < at("What's new in 0.10.0") && at("What's new in 0.10.0") < at("What's new in 0.9.1"));
        assert!(at("What's new in 0.9.2").is_none() && at("Fixes a crash").is_some(), "{shown:?}");
        let button = |rt: &Runtime<State>, label| rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label));
        // Not Android: it fails, says why, and can be tried again.
        rt.click_by_role("button", "Install version 0.10.0");
        test::until(&mut rt, |s| s.updates.error.is_some());
        rt.frame(10.0);
        assert!(texts(&rt).iter().any(|t| t == "Update failed: updates are only on Android"));
        assert!(button(&rt, "Install version 0.10.0").is_some_and(|b| !b.disabled));
    }

    #[cfg(not(feature = "play"))]
    #[test]
    fn a_download_is_not_started_twice() {
        let mut rt = settings(newer);
        install(&mut rt.state, Release { version: "0.10.0".into(), changes: Vec::new(), url: String::new() });
        assert!(INSTALLING.get() && rt.state.updates.error.is_none());
        // Still off after leaving Settings and coming back.
        newer(&mut rt.state);
        rt.invalidate();
        // Looked at before the answer is taken in.
        rt.poll = None;
        rt.frame(1.0);
        assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some("Downloading…") && e.disabled));
    }

    #[cfg(feature = "play")]
    #[test]
    fn a_play_build_neither_checks_nor_installs() {
        assert_eq!(futures::executor::block_on(update::check("en")), Ok(Vec::new()));
        for scene in SCENES {
            let shown = texts(&settings(scene.1));
            assert!(shown.iter().any(|t| t == &format!("Traced {VERSION}")));
            assert!(!shown.iter().any(|t| t.contains("0.10.0") || t.contains("latest") || t == "Try again"), "{shown:?}");
        }
    }
}
