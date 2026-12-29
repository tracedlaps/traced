//! /editor: the app's track editor on a big screen. Draw a track or open a file, then download it
//! as GPX for the app to import (Editor → Import file), gates, sectors, name and tags included.

use dioxus::prelude::*;
use dioxus_i18n::prelude::*;
use traced_core::track::{export, import};
use ui::{
    draft::Draft,
    editor::{import_error, TrackEditor},
};
use unic_langid::langid;

use crate::{Logo, Route};

/// Keeps the draft between visits, as GPX; `None` forgets it.
const STORE: &str = r#"const gpx = await dioxus.recv();
try { gpx ? localStorage.setItem("editor-draft", gpx) : localStorage.removeItem("editor-draft"); } catch {}"#;
const LOAD: &str = r#"try { return localStorage.getItem("editor-draft"); } catch { return null; }"#;
const DOWNLOAD: &str = r#"const [gpx, name] = await dioxus.recv();
const a = Object.assign(document.createElement("a"), { href: URL.createObjectURL(new Blob([gpx], { type: "application/gpx+xml" })), download: name });
a.click();
URL.revokeObjectURL(a.href);"#;

#[component]
pub fn Editor() -> Element {
    use_init_i18n(|| I18nConfig::new(langid!("en")).with_locale((langid!("en"), ui::EN)));
    // The editor waits for the last visit's draft, so the map opens on it.
    let saved = use_resource(|| async {
        let gpx = document::eval(LOAD).join::<Option<String>>().await.ok().flatten()?;
        Some(Draft::from_file(String::new(), import::track(&gpx).ok()?))
    });
    rsx! {
        document::Title { "Track editor · Traced" }
        div { class: "editor-page",
            header {
                Link { class: "brand", to: Route::Home {}, Logo {} "TRACED" }
                span { class: "label", "Track editor" }
            }
            if let Some(initial) = saved() {
                Workbench { initial: initial.unwrap_or_default() }
            }
        }
    }
}

#[component]
fn Workbench(initial: Draft) -> Element {
    let mut draft = use_signal(|| initial);
    let mut tag = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    // Bumped for a new or opened track: a fresh editor, without the old one's undo, fitted to it.
    let mut opened = use_signal(|| 0);
    use_effect(move || {
        let d = draft.read();
        _ = document::eval(STORE).send((d.waypoints.len() >= 2).then(|| export::gpx(&d.builder(false))));
    });

    let mut start = move |d: Draft| {
        draft.set(d);
        tag.set(String::new());
        error.set(None);
        opened += 1;
    };
    let open = move |e: FormEvent| async move {
        let Some(file) = e.files().into_iter().next() else { return };
        let name = file.name();
        match file.read_string().await {
            Ok(text) => match import::track(&text) {
                Ok(track) => {
                    let stem = name.rsplit_once('.').map_or(&*name, |(stem, _)| stem);
                    start(Draft::from_file(stem.replace('_', " "), track));
                }
                Err(e) => error.set(Some(format!("{name}: {}", import_error(&e)))),
            },
            Err(e) => error.set(Some(format!("{name}: {e}"))),
        }
    };
    let download = move |_| {
        draft.write().add_tags(&tag.replace(String::new()));
        let d = draft.read();
        _ = document::eval(DOWNLOAD).send((export::gpx(&d.builder(false)), format!("{}.gpx", d.name.trim())));
    };

    rsx! {
        TrackEditor {
            key: "{opened}",
            draft,
            tag,
            known_tags: Vec::new(),
            length: |m: f64| if m < 1000.0 { format!("{m:.0} m") } else { format!("{:.2} km", m / 1000.0) },
            if let Some(e) = error() {
                p { class: "error", "{e}" }
            }
            div { class: "row",
                button {
                    disabled: draft.read().build().is_err() || draft.read().name.trim().is_empty(),
                    onclick: download,
                    "Download GPX"
                }
                label { class: "button secondary",
                    "Open file"
                    input { r#type: "file", accept: ".gpx,.kml,.csv", hidden: true, onchange: open }
                }
                button { class: "button secondary", onclick: move |_| start(Draft::default()), "New" }
            }
            p { class: "note",
                "Open the GPX in Traced (Editor → Import file) to time it. GPX, KML and CSV files from other apps open here too."
            }
        }
    }
}
