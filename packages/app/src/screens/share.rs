//! A track's card (and GPX) to share, e.g. on WhatsApp, or save to the phone. The preview is the PNG itself,
//! drawn off the UI thread.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use resvg::tiny_skia::Pixmap;
use rune::{Cx, El, Pixels, col, el};
use tokio::task::spawn_blocking;
use traced_core::{
    timing::best_lap,
    track::{Track, export},
};
use uuid::Uuid;

use crate::{
    bg, platform,
    scenes::Scene,
    share,
    state::{Route, State},
    storage::{self, Storage},
    theme::{self, GAP, MAX_W, PAD_X, RADIUS, theme},
    units::{lap_time, timed},
    widgets::{self, Kind, Press, button, checkbox, error, icons, note},
};

/// Everything a card shows: it's redrawn when any of it changes.
type Face = (Uuid, Vec<(String, String, bool)>);

struct Card {
    /// What's shared and saved, and what's previewed.
    png: Arc<Vec<u8>>,
    preview: Pixels,
}

#[derive(Default)]
pub struct Ui {
    without_best: bool,
    without_gpx: bool,
    /// The face being drawn, or drawn last.
    asked: RefCell<Option<Face>>,
    card: Option<(Face, Result<Card, String>)>,
    /// Sharing or saving.
    busy: bool,
    /// How the last one went: a message's key, or the error.
    status: Option<Result<&'static str, String>>,
    /// Set by scenes, which can't wait: draw at once, and show what a phone does.
    scene: bool,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, ui) = (theme(s, cx), &s.share);
    let id = match *s.route() {
        Route::ShareTrack(id) => id,
        _ => Uuid::nil(),
    };
    let Some(track) = s.saved_tracks.iter().find(|t| t.uuid == id) else {
        return widgets::page().child(error(p, t!("track-not-found")));
    };
    let best = best_lap(&s.recordings, id).map(|(_, lap)| lap.duration().as_seconds_f64());
    let length = s.units.length(timed(track));
    let mut stats = vec![(t!("card-length"), length, false), (t!("card-sectors"), track.sectors().count().to_string(), false)];
    stats.extend(best.filter(|_| !ui.without_best).map(|secs| (t!("card-best-lap"), lap_time(secs), true)));
    let face = (id, stats);

    let at_once;
    let card = if ui.scene {
        at_once = Some((face.clone(), render(track, &face.1)));
        &at_once
    } else {
        if ui.asked.borrow().as_ref() != Some(&face) {
            draw(ui, track.clone(), face.clone());
        }
        &ui.card
    };
    // While it's redrawn the old one stays, but isn't sent.
    let png = card.as_ref().filter(|(drawn, _)| *drawn == face).and_then(|(_, c)| c.as_ref().ok()).map(|c| c.png.clone());
    let wide = widgets::wide(cx);
    let width = if wide { 0.72 * cx.window_height() } else { (cx.window_width().min(MAX_W) - 2.0 * PAD_X).min(0.42 * cx.window_height()) };
    let preview = el().w(width).self_center().aspect_ratio(0.8).radius(RADIUS).fill(p.share.bg).role("img").label(track.name.clone());
    let preview = match card {
        Some((_, Ok(card))) => preview.pixels(&card.preview),
        _ => preview,
    };
    let failed = card.as_ref().and_then(|(_, c)| c.as_ref().err());

    let free = !ui.busy;
    let phone = platform::CAN_SHARE || ui.scene;
    let share = phone.then(|| {
        let (track, png) = (track.clone(), png.clone());
        let gpx = !ui.without_gpx;
        [
            checkbox(p, t!("share-with-gpx"), gpx).on_press(|s: &mut State| s.share.without_gpx ^= true),
            widgets::button_with(p, Kind::Primary, icons::SHARE, t!("share"))
                .min_h(60.0)
                .press_if(free && png.is_some(), move |s: &mut State| send(s, &track, png.clone(), gpx, true)),
        ]
    });
    let (image_of, gpx_of) = (track.clone(), track.clone());
    let save_image = button(p, Kind::Secondary, t!("save-image"))
        .press_if(free && png.is_some(), move |s: &mut State| send(s, &image_of, png.clone(), false, false));
    let save_gpx =
        button(p, Kind::Secondary, t!("save-gpx-short")).press_if(free, move |s: &mut State| send(s, &gpx_of, None, true, false));
    let (above, beside) = if wide { (None, Some(preview)) } else { (Some(preview), None) };
    let content = widgets::scroll()
        .children(above)
        .children(best.map(|_| checkbox(p, t!("share-with-best"), !ui.without_best).on_press(|s: &mut State| s.share.without_best ^= true)))
        .children(share.into_iter().flatten())
        .child(widgets::equal_row([save_image, save_gpx]))
        .children(failed.map(|e| error(p, t!("share-failed", error: e))))
        .children(ui.status.as_ref().map(|status| match status {
            Ok(done) => note(p, crate::i18n::tr(done)),
            Err(e) => error(p, t!("share-failed", error: e)),
        }));
    let title = widgets::h1(p, t!("share-track")).font(theme::number_to(24.0, 700.0, 32.0));
    let top = widgets::top(p, title, None);
    match beside {
        Some(preview) => widgets::sides(0.8, col().center().child(preview), col().gap(GAP).child(top).child(content)),
        None => widgets::page().child(top).child(content),
    }
}

/// The card as the PNG that will be shared, and that PNG decoded to preview it.
fn render(track: &Arc<Track>, stats: &[(String, String, bool)]) -> Result<Card, String> {
    let png = share::card_png(&share::card_svg(track, stats))?;
    // The card is opaque, so its premultiplied pixels are the plain ones.
    let pixmap = Pixmap::decode_png(&png).map_err(|e| e.to_string())?;
    let preview = Pixels::from_rgba(pixmap.width(), pixmap.height(), pixmap.take());
    Ok(Card { png: Arc::new(png), preview })
}

fn draw(ui: &Ui, track: Arc<Track>, face: Face) {
    ui.asked.replace(Some(face.clone()));
    let stats = face.1.clone();
    let work = async move { spawn_blocking(move || render(&track, &stats)).await.map_err(|e| e.to_string())? };
    bg::run(work, |s, card| arrived(s, face, card));
}

/// A card for an older choice is dropped.
fn arrived(s: &mut State, face: Face, card: Result<Card, String>) {
    if s.share.asked.borrow().as_ref() == Some(&face) {
        s.share.card = Some((face, card));
    }
}

/// Writes the card and/or the GPX, then hands them to the share sheet or saves the one.
fn send(s: &mut State, track: &Track, png: Option<Arc<Vec<u8>>>, gpx: bool, sheet: bool) {
    (s.share.busy, s.share.status) = (true, None);
    let (storage, id, name) = (s.storage.clone(), track.uuid, track.name.clone());
    let work = async move {
        let title = name.clone();
        let write = move || {
            let dir = storage::share_dir().ok_or("no share dir")?;
            files(&dir, &name, png.as_ref().map(|png| png.as_slice()), gpx.then(|| gpx_of(&storage, id)).transpose()?)
        };
        let mut files = spawn_blocking(write).await.map_err(|e| e.to_string())??;
        if sheet {
            return platform::share_files(files, title).await.map(|()| false);
        }
        let file = files.swap_remove(0);
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
        platform::save_file(file, name).await
    };
    bg::run(work, sent);
}

/// `Ok(true)`: saved. A share or a cancelled save says nothing.
fn sent(s: &mut State, result: Result<bool, String>) {
    s.share.busy = false;
    s.share.status = match result {
        Ok(saved) => saved.then_some(Ok("share-saved")),
        Err(e) => Some(Err(e)),
    };
}

fn gpx_of(storage: &Storage, id: Uuid) -> Result<String, String> {
    Ok(export::gpx(&storage.load_spec(id).ok_or("track not saved")?))
}

/// The card and the GPX, whichever there are, in `dir` under the track's name, card first.
fn files(dir: &Path, name: &str, png: Option<&[u8]>, gpx: Option<String>) -> Result<Vec<PathBuf>, String> {
    // What no file system takes, and not past its longest name.
    let reserved = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let stem: String = name.chars().take(60).map(|c| if reserved(c) { '-' } else { c }).collect();
    [("png", png), ("gpx", gpx.as_ref().map(|g| g.as_bytes()))]
        .into_iter()
        .filter_map(|(extension, bytes)| {
            let path = dir.join(format!("{stem}.{extension}"));
            Some(fs::write(&path, bytes?).map(|()| path).map_err(|e| e.to_string()))
        })
        .collect()
}

/// The first preset's, as a phone shows it.
fn scene(s: &mut State) {
    s.show(Route::ShareTrack(Uuid::from_u128(1)));
    s.share.scene = true;
}

/// With a lap of 52.3 s on it.
fn with_best(s: &mut State) {
    use traced_core::{
        store::SavedRecording,
        track::{Completed, Session},
    };
    scene(s);
    let lap = r#"{"crossings":["2026-05-01T10:00:00Z","2026-05-01T10:00:52.300Z"],"gps_gap":false}"#;
    let completed = Completed::Laps(vec![serde_json::from_str(lap).expect("a lap")]);
    s.recordings = vec![SavedRecording {
        id: Uuid::nil(),
        started_at: Default::default(),
        session: Some(Session { track_id: Uuid::from_u128(1), completed }),
        speedometer: Default::default(),
        g: None,
        interrupted: false,
    }];
}

pub const SCENES: &[Scene] = &[
    ("share", with_best),
    ("share-no-best", scene),
    ("share-saved", |s| {
        with_best(s);
        s.share.status = Some(Ok("share-saved"));
    }),
    ("share-failed", |s| {
        scene(s);
        s.share.status = Some(Err("no share dir".into()));
    }),
];

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use super::*;
    use crate::test;

    /// The share screen as it runs, its card drawn in the background.
    fn shared() -> Runtime<State> {
        let mut rt = test::app_at((412.0, 1400.0), true);
        with_best(&mut rt.state);
        rt.state.share.scene = false;
        rt.frame(0.0);
        test::until(&mut rt, |s| s.share.card.is_some());
        rt.frame(10.0);
        rt
    }

    fn card(s: &State) -> (&Face, &Card) {
        let (face, card) = s.share.card.as_ref().unwrap();
        (face, card.as_ref().unwrap())
    }

    fn disabled(rt: &Runtime<State>, label: &str) -> Option<bool> {
        rt.elements().into_iter().find(|e| e.label.as_deref() == Some(label)).map(|e| e.disabled)
    }

    #[test]
    fn the_preview_is_the_shared_png_and_follows_the_best_lap_choice() {
        let mut rt = shared();
        let (face, first) = card(&rt.state);
        assert_eq!(face.1.last().unwrap().1, "0:52.3");
        assert_eq!(first.png[..8], *b"\x89PNG\r\n\x1a\n");
        let decoded = Pixmap::decode_png(&first.png).unwrap();
        assert_eq!(first.preview.size(), (decoded.width(), decoded.height()));
        let (face, png) = (face.clone(), first.png.clone());

        // The new card isn't taken in until the poll is back.
        let poll = rt.poll.take();
        rt.click_by_role("checkbox", "Show my best lap");
        assert_eq!(disabled(&rt, "Save image"), Some(true), "not the old card meanwhile");
        rt.poll = poll;
        test::until(&mut rt, |s| card(s).0 != &face);
        rt.frame(11.0);
        assert_eq!(card(&rt.state).0.1.len(), 2);
        assert_ne!(card(&rt.state).1.png, png);
        assert_eq!(disabled(&rt, "Save image"), Some(false));
        // A late reply for the earlier choice.
        let kept = card(&rt.state).1.png.clone();
        arrived(&mut rt.state, face, Err("late".into()));
        assert_eq!(card(&rt.state).1.png, kept);
    }

    #[test]
    fn buttons_wait_and_say_how_it_went() {
        let mut rt = shared();
        // A phone's controls, on the card drawn in the background.
        assert_eq!(disabled(&rt, "Share"), None, "no share sheet here");
        rt.state.share.busy = true;
        rt.invalidate();
        rt.frame(11.0);
        for label in ["Save image", "Save GPX"] {
            assert_eq!(disabled(&rt, label), Some(true), "{label}");
        }
        for (result, says) in [(Ok(true), Some("Saved.")), (Ok(false), None), (Err("disk full".into()), Some("Couldn't share: disk full"))]
        {
            sent(&mut rt.state, result);
            rt.invalidate();
            rt.frame(12.0);
            let status = rt.elements().into_iter().filter_map(|e| e.text).find(|t| t == "Saved." || t.starts_with("Couldn't"));
            assert_eq!((status.as_deref(), rt.state.share.busy), (says, false));
        }
    }

    #[test]
    fn a_track_name_makes_a_valid_file_name() {
        let dir = std::env::temp_dir().join(format!("traced-share-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let storage = Storage::memory();
        let gpx = gpx_of(&storage, Uuid::from_u128(1)).unwrap();
        let written = files(&dir, "Kart/A\\B: \"1\" <2>|3?*\n", Some(b"png"), Some(gpx)).unwrap();
        let names: Vec<_> = written.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["Kart-A-B- -1- -2--3---.png", "Kart-A-B- -1- -2--3---.gpx"]);
        assert!(written.iter().all(|p| p.parent() == Some(&*dir)) && fs::read(&written[1]).unwrap().starts_with(b"<?xml"));
        // Longer than any file system takes, in four-byte letters.
        assert_eq!(files(&dir, &"𝕂".repeat(300), None, Some(String::new())).unwrap().len(), 1);
        assert!(gpx_of(&storage, Uuid::nil()).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_track_says_so() {
        let mut rt = test::app();
        rt.state.show(Route::ShareTrack(Uuid::nil()));
        rt.frame(0.0);
        assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Track not found.")));
    }
}
