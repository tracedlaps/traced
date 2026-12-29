//! The Editor tab: draw a track, record one, import another app's export, or pick a saved one.

use rune::{Cx, El, col, el};
use traced_core::track::import::{self, ImportError};

use super::editor;
use crate::{
    bg,
    draft::Draft,
    platform::{self, PickedFile},
    scenes::Scene,
    state::{Route, State},
    theme::{SMALL_GAP, theme},
    widgets::{self, Kind, Press},
};

#[derive(Default)]
pub struct Ui {
    error: Option<Error>,
}

/// Why no file was imported.
enum Error {
    Io(String),
    /// The file of this name.
    File(String, ImportError),
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = theme(s, cx);
    let content = widgets::scroll()
        .child(widgets::button(p, Kind::Primary, t!("create-track")).on_press(|s: &mut State| s.push(Route::NewTrack)))
        // The recorder runs one thing at a time.
        .child(
            widgets::button(p, Kind::Secondary, t!("record-track"))
                .press_if(!s.recorder.busy(), |s: &mut State| s.push(Route::RecordTrack)),
        )
        .child(widgets::button(p, Kind::Secondary, t!("import-file")).on_press(|_: &mut State| {
            open(async {
                match platform::pick_file().await {
                    Ok(Some(file)) => read(file).map(Some),
                    Ok(None) => Ok(None),
                    Err(e) => Err(Error::Io(e)),
                }
            })
        }))
        .children(s.import.error.as_ref().map(|e| {
            widgets::error(
                p,
                match e {
                    Error::Io(e) => e.clone(),
                    Error::File(name, e) => format!("{name}: {}", import_error(e)),
                },
            )
            .key("error")
        }))
        .children((!s.saved_tracks.is_empty()).then(|| {
            let tracks = s.saved_tracks.iter().map(|t| {
                let id = t.uuid;
                let card = widgets::card(p, false).role("button").label(t.name.as_str()).child(widgets::body(p, &t.name));
                card.on_press(move |s: &mut State| s.push(Route::EditTrack(id)))
            });
            widgets::section(p).child(widgets::h2(p, t!("edit-saved-track"))).child(col().gap(SMALL_GAP).children(tracks))
        }))
        // Another app's file, once per file.
        .children(s.incoming.as_ref().map(|file| {
            el().key(file.path.to_string_lossy()).on_mount(|s: &mut State, _| {
                if let Some(file) = s.incoming.take() {
                    open(async { read(file).map(Some) });
                }
            })
        }));
    widgets::page().child(widgets::h1(p, t!("editor"))).child(content)
}

/// Opens what's `read` in the editor, unless the screen was left meanwhile.
fn open(read: impl Future<Output = Result<Option<Draft>, Error>> + Send + 'static) {
    bg::run(read, |s, read| match read {
        Ok(Some(draft)) if *s.route() == Route::Import => editor::edit(s, draft),
        Ok(_) => {}
        Err(e) => s.import.error = Some(e),
    });
}

fn read(PickedFile { name, path }: PickedFile) -> Result<Draft, Error> {
    let text = std::fs::read_to_string(path).map_err(|e| Error::Io(format!("{name}: {e}")))?;
    match import::track(&text) {
        Ok(track) => Ok(Draft::from_file(name.rsplit_once('.').map_or(&*name, |(stem, _)| stem).replace('_', " "), track)),
        Err(e) => Err(Error::File(name, e)),
    }
}

/// Why a file doesn't import, for the user.
fn import_error(e: &ImportError) -> String {
    match e {
        ImportError::Unrecognised => t!("import-unrecognised"),
        ImportError::BadLine(line) => t!("import-bad-line", line: *line),
        ImportError::Xml(e) => t!("import-bad-xml", detail: e.to_string()),
    }
}

pub const SCENES: &[Scene] = &[
    ("import", |s| s.show(Route::Import)),
    ("import-error", |s| {
        s.show(Route::Import);
        s.import.error = Some(Error::File("track_day.csv".into(), ImportError::BadLine(12)));
    }),
];

#[cfg(test)]
mod tests {
    use rune::Runtime;

    use super::*;
    use crate::{test, tracks::PRESETS};

    /// Another app opens `text` as `name`, and `done` with it.
    fn opens(rt: &mut Runtime<State>, name: &str, text: &str, done: fn(&State) -> bool) {
        let path = std::env::temp_dir().join(format!("traced-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        rt.update(|s, _| {
            s.incoming = Some(PickedFile { name: name.into(), path: path.clone() });
            s.push(Route::Import);
        });
        test::until(rt, done);
        assert_eq!(rt.state.incoming, None);
        std::fs::remove_file(path).unwrap();
    }

    fn says(rt: &Runtime<State>, words: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_deref() == Some(words))
    }

    #[test]
    fn files_from_other_apps_open_in_the_editor() {
        let kml = r#"<kml xmlns="http://www.opengis.net/kml/2.2"><Document><Placemark><LineString><coordinates>
            6.21,49.81,0 6.22,49.82,0 6.23,49.83,0</coordinates></LineString></Placemark></Document></kml>"#;
        let gpx = traced_core::track::export::gpx(&PRESETS[0].track);
        let files = [
            ("My_drive.csv", "lat,lon\n49.81,6.21\n49.82,6.22\n", "My drive", 2),
            ("line.kml", kml, "line", 3),
            // Traced's own keeps its name and gates.
            ("export.gpx", &*gpx, PRESETS[0].track.name(), 41),
        ];
        let mut rt = test::app_at((412.0, 1800.0), true);
        rt.state.show(Route::Tracks);
        for (file, text, name, points) in files {
            // Cold or while editing another.
            opens(&mut rt, file, text, |s| *s.route() == Route::NewTrack);
            rt.frame(0.0);
            assert!(says(&rt, name) && says(&rt, "Discard"), "{name}");
            let shown = rt.elements().iter().filter(|e| e.key.as_ref().is_some_and(|k| k.starts_with("point-"))).count();
            assert_eq!(shown, points);
        }
        rt.click_by_role("button", "Discard");
        assert_eq!(*rt.state.route(), Route::Import);
    }

    #[test]
    fn a_broken_file_is_named_with_whats_wrong_in_the_language_shown() {
        let mut rt = test::app();
        rt.state.show(Route::Import);
        for (file, text, why) in [
            ("a.csv", "lat,lon\n49.8,6.2\nx,y\n", "Line 3 has no valid latitude and longitude."),
            ("b.txt", "hello", "Not a CSV with latitude and longitude columns, a GPX or a KML file."),
        ] {
            opens(&mut rt, file, text, |s| s.import.error.is_some());
            rt.frame(0.0);
            assert!(says(&rt, &format!("{file}: {why}")), "{file}");
        }
        opens(&mut rt, "c.gpx", "<gpx><trk></gpx>", |s| s.import.error.is_some());
        rt.frame(0.0);
        let shown = |rt: &Runtime<State>, words: &str| rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.starts_with(words)));
        assert!(shown(&rt, "c.gpx: Not valid XML: "));
        rt.set_languages(["pt-PT"]);
        rt.frame(0.0);
        assert!(shown(&rt, "c.gpx: ") && !shown(&rt, "c.gpx: Not valid"));
        assert_eq!(*rt.state.route(), Route::Import);
    }

    #[test]
    fn the_editor_tab_leads_to_each_way() {
        let mut rt = test::app();
        for (button, route) in [
            ("Create new track", Route::NewTrack),
            ("Record a track", Route::RecordTrack),
            ("Mondercange ACL Karting", Route::EditTrack(PRESETS[0].track.uuid())),
        ] {
            rt.update(|s, _| s.show(Route::Import));
            rt.frame(0.0);
            rt.click_by_role("button", button);
            assert_eq!(*rt.state.route(), route);
        }
        // While something runs there's no recording a track.
        rt.update(|s, _| {
            super::super::live::timed(s);
            s.push(Route::Import);
        });
        rt.frame(0.0);
        assert!(rt.elements().iter().any(|e| e.label.as_deref() == Some("Record a track") && e.disabled));
    }
}
