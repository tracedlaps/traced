use std::{collections::BTreeSet, sync::Arc};

use dioxus::prelude::*;
use dioxus_i18n::t;
use traced_core::track::{import, Track};
use ui::{
    draft::Draft,
    editor::{import_error, TrackEditor},
};
use uuid::Uuid;

use crate::{recorder::RecorderCtx, storage, units::Units, Route};

/// The Editor tab: create a track on the map, import another app's export, or pick a saved one.
#[component]
pub fn Import() -> Element {
    let tracks = use_context::<Signal<Vec<Arc<Track>>>>();
    let mut imported = use_signal(|| None::<Draft>);
    let mut error = use_signal(|| None::<String>);
    if let Some(initial) = imported() {
        return rsx! { Editor { initial, on_close: move |_| imported.set(None) } };
    }

    let mut load = move |file: storage::PickedFile| match std::fs::read_to_string(&file.path)
        .map_err(|e| e.to_string())
        .and_then(|text| import::track(&text).map_err(|e| import_error(&e)))
    {
        Ok(track) => {
            let stem = file.name.rsplit_once('.').map_or(&*file.name, |(stem, _)| stem);
            error.set(None);
            imported.set(Some(Draft::from_file(stem.replace('_', " "), track)));
        }
        Err(e) => error.set(Some(format!("{}: {e}", file.name))),
    };
    // A file opened from another app lands here.
    let mut incoming = use_context::<Signal<Option<storage::PickedFile>>>();
    use_effect(move || {
        if let Some(file) = incoming.write().take() {
            load(file);
        }
    });
    let pick = move |_| async move {
        match storage::pick_file().await {
            Ok(None) => {}
            Ok(Some(file)) => load(file),
            Err(e) => error.set(Some(e)),
        }
    };

    rsx! {
        main { class: "form",
            h1 { {t!("editor")} }
            div { class: "scroll",
                Link { class: "button", to: Route::NewTrack {}, {t!("create-track")} }
                Link { class: "button secondary", to: Route::RecordTrack {}, {t!("record-track")} }
                button { class: "button secondary", onclick: pick, {t!("import-file")} }
                if let Some(e) = error() {
                    p { class: "error", "{e}" }
                }
                if !tracks.read().is_empty() {
                    section { class: "backup",
                        h2 { {t!("edit-saved-track")} }
                        ul { class: "tracks",
                            for t in tracks.read().iter() {
                                li {
                                    Link { to: Route::EditTrack { id: t.uuid }, "{t.name}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
pub fn NewTrack() -> Element {
    rsx! {
        Editor {
            initial: Draft::default(),
            on_close: move |_| _ = navigator().push(Route::Import {}),
        }
    }
}

#[component]
pub fn EditTrack(id: Uuid) -> Element {
    let spec = use_hook(|| storage::load_spec(id));
    match spec {
        Some(spec) => rsx! {
            Editor {
                initial: Draft::from_spec(&spec),
                on_close: move |_| _ = navigator().push(Route::Tracks {}),
            }
        },
        None => rsx! {
            main { class: "form",
                h1 { {t!("edit-track")} }
                p { class: "note", {t!("track-not-found")} }
            }
        },
    }
}

/// The shared map editor, saving (or deleting) the track `initial` was loaded from.
#[component]
pub(super) fn Editor(initial: Draft, on_close: EventHandler) -> Element {
    let mut tracks = use_context::<Signal<Vec<Arc<Track>>>>();
    let ctx = use_context::<RecorderCtx>();
    let id = initial.uuid;
    let original = use_hook(|| (initial.waypoints.len() >= 2).then(|| initial.builder(false)));
    let mut draft = use_signal(|| initial);
    let mut tag = use_signal(String::new);
    let mut error = use_signal(|| None::<String>);
    let mut confirm_delete = use_signal(|| None::<usize>);
    // Other tracks' tags, to reuse rather than retype.
    let known_tags: Vec<_> = tracks.read().iter().flat_map(|t| t.tags.clone()).collect::<BTreeSet<_>>().into_iter().collect();

    // Its gates can't move, nor it go, while it's being recorded.
    let live = ctx.recording.read().is_some()
        && ctx.track.read().as_ref().map(|t| t.uuid) == id;
    let moved = original.as_ref().is_some_and(|o| {
        let d = draft.read();
        d.waypoints.len() >= 2 && !o.same_geometry(&d.builder(false))
    });

    let save = move |_| {
        draft.write().add_tags(&tag.replace(String::new()));
        let track = draft.read().builder(false);
        let Ok(built) = track.clone().build() else {
            return;
        };
        if storage::put_track(&track).is_none() {
            error.set(Some(t!("save-failed")));
            return;
        }
        let built = Arc::new(built);
        let mut all = tracks.write();
        match all.iter().position(|t| t.uuid == built.uuid) {
            Some(i) => all[i] = built,
            None => all.push(built),
        }
        drop(all);
        navigator().push(Route::Tracks {});
    };
    let mut delete = move |id: Uuid| {
        if storage::delete_track(id).is_none() {
            error.set(Some(t!("delete-failed")));
            return;
        }
        tracks.write().retain(|t| t.uuid != id);
        navigator().push(Route::Tracks {});
    };

    rsx! {
        TrackEditor { draft, tag, known_tags, length: |m| Units::current().length(m),
            if let Some(e) = error() {
                p { class: "error", "{e}" }
            }
            if live {
                p { class: "note", {t!("live-track-locked")} }
            }
            div { class: "row",
                button {
                    disabled: draft.read().build().is_err() || draft.read().name.trim().is_empty() || live && moved,
                    onclick: save,
                    {t!("save-track")}
                }
                button {
                    class: "button secondary",
                    onclick: move |_| on_close(()),
                    {t!(if id.is_some() { "cancel" } else { "discard" })}
                }
            }
            if let Some(id) = id {
                section { class: "backup",
                    if let Some(n) = confirm_delete() {
                        p { class: "error",
                            {t!("delete-warning", count: n)}
                        }
                        button { class: "stop", onclick: move |_| delete(id), {t!("delete-track")} }
                        button { class: "button secondary", onclick: move |_| confirm_delete.set(None), {t!("keep-track")} }
                    } else {
                        button {
                            class: "button secondary",
                            disabled: live,
                            onclick: move |_| {
                                let n = storage::recordings()
                                    .into_iter()
                                    .filter(|r| r.session.as_ref().is_some_and(|s| s.track_id == id))
                                    .count();
                                confirm_delete.set(Some(n));
                            },
                            {t!("delete-track")}
                        }
                    }
                }
            }
        }
    }
}
