//! The map editor both apps share: the map, and a sheet to draw, place gates, name and tag.

use dioxus::prelude::*;
use dioxus_i18n::t;
use traced_core::track::{import::ImportError, Track, TrackBuildError};

use crate::{
    draft::{Draft, Mode},
    map::{Map, MapEvent, Overlay, View},
};

/// Why a track doesn't build, for the user, `length` formatting metres.
pub fn track_error(e: &TrackBuildError, length: impl Fn(f64) -> String) -> String {
    match *e {
        TrackBuildError::TooFewWaypoints => t!("too-few-waypoints"),
        TrackBuildError::PlacementOffTrack { distance } => t!("placement-off-track", distance: length(distance)),
        TrackBuildError::PlacementBeyondTrack { overshoot } => t!("placement-beyond-track", distance: length(overshoot)),
        TrackBuildError::FinishBeforeStart => t!("finish-before-start"),
        TrackBuildError::SectorOutsideTrack { .. } => t!("sector-outside"),
    }
}

/// Why a file doesn't import, for the user.
pub fn import_error(e: &ImportError) -> String {
    match e {
        ImportError::Unrecognised => t!("import-unrecognised"),
        ImportError::BadLine(line) => t!("import-bad-line", line: *line),
        ImportError::Xml(e) => t!("import-bad-xml", detail: e.to_string()),
    }
}

/// Start to finish (m), or a lap: what's timed, without lead-in or lead-out waypoints.
pub fn timed_m(track: &Track) -> f64 {
    track.sectors().map(|s| s.length).sum()
}

/// Lay out `draft`'s waypoints on the map, name and tag it, say whether it loops, and place its
/// start, finish and sector gates on waypoints. `tag` is the tag being typed, for the app to add
/// on save; `known_tags` are offered to reuse; `length` formats metres. `children` go last in the
/// sheet: the app's own actions, like save.
#[component]
pub fn TrackEditor(
    draft: Signal<Draft>,
    tag: Signal<String>,
    known_tags: Vec<String>,
    length: Callback<f64, String>,
    children: Element,
) -> Element {
    // Earlier drafts, for undo; the name and tags aren't undone.
    let mut history = use_signal(Vec::<Draft>::new);
    let mut mode = use_signal(|| Mode::Draw);
    let mut selected = use_signal(|| None::<usize>);
    let suggestions: Vec<_> = known_tags.into_iter().filter(|t| !draft.read().tags.contains(t)).collect();

    // Length and sectors, or why the draft doesn't build; and the track drawn over the map.
    let preview = use_memo(move || {
        let d = draft.read();
        let built = d.build();
        let summary = built
            .as_ref()
            .map(|t| format!("{} · {}", length.call(timed_m(t)), t!("sector-count", count: t.sectors().count())))
            .map_err(|e| track_error(e, |m| length.call(m)));
        // Still drawn when a placement is what fails, just with gates on the ends only.
        let track = built.ok().or_else(|| (d.waypoints.len() >= 2).then(|| d.builder(true).build().ok()).flatten());
        (summary, track.as_ref().map(Overlay::of))
    });
    let view = use_memo(move || {
        let d = draft.read();
        View {
            points: d.waypoints.iter().map(|&w| w.into()).collect(),
            classes: (0..d.waypoints.len()).map(|i| d.class(i, selected() == Some(i))).collect(),
            closed: d.closed,
            midpoints: mode() == Mode::Draw,
            overlay: preview().1,
            ..View::default()
        }
    });

    let mut commit = move |d: Draft| history.write().push(draft.replace(d));
    let on_event = move |e: MapEvent| {
        let mut d = draft();
        match (e, mode()) {
            (MapEvent::TapMap(p), Mode::Draw) => d.insert(d.waypoints.len(), p.into()),
            (MapEvent::TapMap(_), _) => return,
            (MapEvent::TapMarker(i), Mode::Draw) => {
                return selected.set((selected() != Some(i)).then_some(i));
            }
            (MapEvent::TapMarker(i), m) => d.place(m, i),
            (MapEvent::Drag(i, p), _) => d.waypoints[i] = p.into(),
            (MapEvent::Insert(i, p), _) => d.insert(i + 1, p.into()),
        }
        if !matches!(e, MapEvent::Drag(..)) {
            selected.set(None);
        }
        commit(d);
    };
    let closed = draft.read().closed;
    let modes: &[(Mode, &str)] = match closed {
        true => &[(Mode::Draw, "mode-draw"), (Mode::Start, "mode-gate"), (Mode::Sector, "mode-sectors")],
        false => &[
            (Mode::Draw, "mode-draw"),
            (Mode::Start, "mode-start"),
            (Mode::Finish, "mode-finish"),
            (Mode::Sector, "mode-sectors"),
        ],
    };

    rsx! {
        main { class: "map-editor",
            Map { view, on_event }
            div { class: "sheet form",
                div { class: "modes",
                    for &(m , label) in modes {
                        button {
                            class: if mode() == m { "button" } else { "button secondary" },
                            onclick: move |_| {
                                mode.set(m);
                                selected.set(None);
                            },
                            {t!(label)}
                        }
                    }
                }
                p { class: "note",
                    // A `t!` per key, so the i18n test sees them all.
                    {match mode() {
                        Mode::Draw if selected().is_some() => t!("hint-selected"),
                        Mode::Draw => t!("hint-draw"),
                        Mode::Sector => t!("hint-sectors"),
                        _ => t!("hint-gate"),
                    }}
                }
                div { class: "row",
                    button {
                        class: "button secondary",
                        disabled: history.read().is_empty(),
                        onclick: move |_| {
                            if let Some(prev) = history.write().pop() {
                                let Draft { name, tags, .. } = draft();
                                draft.set(Draft { name, tags, ..prev });
                                selected.set(None);
                            }
                        },
                        {t!("undo")}
                    }
                    button {
                        class: "button secondary",
                        disabled: draft.read().waypoints.len() < 2,
                        onclick: move |_| {
                            let mut d = draft();
                            d.reverse();
                            // An Open track's gates swap ends, so it's timed the other way too.
                            if !d.closed {
                                (d.start, d.finish) = (d.finish, d.start);
                            }
                            selected.set(None);
                            commit(d);
                        },
                        {t!("reverse")}
                    }
                    if let Some(i) = selected() {
                        button {
                            class: "stop",
                            onclick: move |_| {
                                let mut d = draft();
                                d.remove(i);
                                selected.set(None);
                                commit(d);
                            },
                            {t!("delete-point")}
                        }
                    }
                }
                label { class: "field",
                    {t!("name")}
                    input { r#type: "text", value: "{draft.read().name}", oninput: move |e| draft.write().name = e.value() }
                }
                label { class: "field",
                    {t!("tags")}
                    input {
                        r#type: "text",
                        placeholder: t!("tags-hint"),
                        value: "{tag}",
                        // A comma, Enter or leaving the field adds what's typed.
                        oninput: move |e| match e.value().rsplit_once(',') {
                            Some((done, rest)) => {
                                draft.write().add_tags(done);
                                tag.set(rest.into());
                            }
                            None => tag.set(e.value()),
                        },
                        onchange: move |_| draft.write().add_tags(&tag.replace(String::new())),
                    }
                }
                if !draft.read().tags.is_empty() || !suggestions.is_empty() {
                    div { class: "tags",
                        for (i , t) in draft.read().tags.iter().enumerate() {
                            button { class: "tag", onclick: move |_| _ = draft.write().tags.remove(i), "{t} ×" }
                        }
                        for t in suggestions {
                            button { class: "tag suggestion", onclick: move |_| draft.write().add_tags(&t), "+ {t}" }
                        }
                    }
                }
                label { class: "check",
                    input {
                        r#type: "checkbox",
                        checked: closed,
                        onchange: move |e| {
                            draft.write().closed = e.checked();
                            if mode() == Mode::Finish {
                                mode.set(Mode::Start);
                            }
                        },
                    }
                    {t!("closed-loop")}
                }
                match preview().0 {
                    Ok(summary) => rsx! { small { "{summary}" } },
                    Err(e) => rsx! { p { class: "error", "{e}" } },
                }
                {children}
            }
        }
    }
}
