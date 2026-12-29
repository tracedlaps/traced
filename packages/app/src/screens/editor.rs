//! The track editor, for a new, recorded, imported or saved track: the map, and a sheet to draw, place gates, name and
//! tag it. `Draft` has the rules.

use std::{collections::BTreeSet, mem, sync::Arc};

use rune::{Cx, El, ScrollSpec, TextEdit, col, row};
use traced_core::track::{Track, TrackBuildError, TrackBuilder};
use uuid::Uuid;

use crate::{
    bg,
    draft::{Draft, Mode},
    map::{self, Map, MapEvent, Options, View},
    recorder::Run,
    scenes::Scene,
    state::{Route, State},
    storage::Storage,
    theme::{self, BORDER, GAP, Palette, SMALL_GAP, theme},
    track_view::Drawing,
    units::Units,
    widgets::{self, Kind, Press},
};

pub struct Ui {
    /// Its name is in `name` until it's saved.
    pub draft: Draft,
    /// As it was opened, to tell whether its gates moved.
    original: Option<TrackBuilder>,
    /// Earlier drafts, for undo; the name and tags aren't undone.
    history: Vec<Draft>,
    mode: Mode,
    pub selected: Option<usize>,
    built: Result<Arc<Track>, TrackBuildError>,
    /// `built`, or while a placement is what fails, the track with gates on its ends only.
    drawn: Option<Arc<Track>>,
    pub name: TextEdit,
    tag: TextEdit,
    pub map: Map,
    error: Option<fn() -> String>,
    /// How many recordings go with it, while deleting it waits for a yes.
    deleting: Option<usize>,
    /// Being saved or deleted.
    busy: bool,
    /// The track to edit isn't there.
    missing: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new(Draft::default())
    }
}

impl Ui {
    fn new(draft: Draft) -> Self {
        let mut ui = Self {
            original: (draft.waypoints.len() >= 2).then(|| draft.builder(false)),
            name: TextEdit::new(draft.name.as_str()),
            draft: Draft::default(),
            history: Vec::new(),
            mode: Mode::Draw,
            selected: None,
            built: Err(TrackBuildError::TooFewWaypoints),
            drawn: None,
            tag: TextEdit::new(""),
            map: Map::default(),
            error: None,
            deleting: None,
            busy: false,
            missing: false,
        };
        ui.set(draft);
        ui
    }

    /// Saved track `id`.
    fn load(storage: &Storage, id: Uuid) -> Self {
        match storage.load_spec(id) {
            Some(spec) => Self::new(Draft::from_spec(&spec)),
            None => Self { missing: true, ..Self::default() },
        }
    }

    /// Shows `draft`; the one before it.
    fn set(&mut self, draft: Draft) -> Draft {
        self.built = draft.build().map(Arc::new);
        let bare = || (draft.waypoints.len() >= 2).then(|| draft.builder(true).build().ok()).flatten().map(Arc::new);
        self.drawn = self.built.as_ref().ok().cloned().or_else(bare);
        mem::replace(&mut self.draft, draft)
    }

    fn commit(&mut self, draft: Draft) {
        let was = self.set(draft);
        self.history.push(was);
    }

    fn undo(&mut self) {
        if let Some(was) = self.history.pop() {
            let tags = mem::take(&mut self.draft.tags);
            self.set(Draft { tags, ..was });
            self.selected = None;
        }
    }

    fn reverse(&mut self) {
        let mut d = self.draft.clone();
        d.reverse();
        // An open track's gates swap ends, so it's timed the other way too.
        if !d.closed {
            mem::swap(&mut d.start, &mut d.finish);
        }
        self.selected = None;
        self.commit(d);
    }

    fn map(&mut self, e: MapEvent) {
        let mut d = self.draft.clone();
        match (e, self.mode) {
            (MapEvent::TapMap(p), Mode::Draw) => d.insert(d.waypoints.len(), p),
            (MapEvent::TapMap(_), _) => return,
            (MapEvent::TapMarker(i), Mode::Draw) => {
                self.selected = (self.selected != Some(i)).then_some(i);
                return;
            }
            (MapEvent::TapMarker(i), mode) => d.place(mode, i),
            (MapEvent::Drag(i, p), _) => d.waypoints[i] = p,
            (MapEvent::Insert(i, p), _) => d.insert(i + 1, p),
        }
        if !matches!(e, MapEvent::Drag(..)) {
            self.selected = None;
        }
        self.commit(d);
    }

    /// Adds what's typed as a tag.
    fn add_tag(&mut self) {
        self.draft.add_tags(&self.tag.text);
        self.tag.amend_text("");
    }
}

/// Edits `draft` in place of the screen it came from.
pub fn edit(s: &mut State, draft: Draft) {
    s.replace(Route::NewTrack);
    s.editor = Ui::new(draft);
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, ui) = (theme(s, cx), &s.editor);
    let d = &ui.draft;
    if let Route::EditTrack(id) = *s.route()
        && d.uuid != Some(id)
    {
        let page = widgets::page().key(id.to_string()).child(widgets::h1(p, t!("edit-track")));
        return match ui.missing {
            true => page.child(widgets::note(p, t!("track-not-found"))),
            false => page.on_mount(move |s: &mut State, _| s.editor = Ui::load(&s.storage, id)),
        };
    }
    let view = View {
        points: d.waypoints.clone(),
        classes: (0..d.waypoints.len()).map(|i| d.class(i, ui.selected == Some(i))).collect(),
        closed: d.closed,
        midpoints: ui.mode == Mode::Draw,
        overlay: ui.drawn.clone(),
    };
    let map = map::map(p, &ui.map, &view, Options::default(), |s| &mut s.editor.map, |s, e| s.editor.map(e));
    let known: BTreeSet<_> = s.saved_tracks.iter().flat_map(|t| &t.tags).filter(|t| !d.tags.contains(t)).collect();
    let tags = d.tags.iter().enumerate().map(|(i, t)| {
        widgets::chip(p, format!("{t} ×")).key(t.as_str()).on_press(move |s: &mut State| {
            s.editor.draft.tags.remove(i);
        })
    });
    let suggestions = known.iter().map(|&t| {
        let tag = t.clone();
        widgets::suggestion(p, format!("+ {t}")).key(format!("+ {t}")).on_press(move |s: &mut State| s.editor.draft.add_tags(&tag))
    });
    let hint = match ui.mode {
        Mode::Draw if ui.selected.is_some() => t!("hint-selected"),
        Mode::Draw => t!("hint-draw"),
        Mode::Sector => t!("hint-sectors"),
        _ => t!("hint-gate"),
    };
    let summary = match &ui.built {
        Ok(track) => widgets::small(p, s.units.track(track)),
        Err(e) => widgets::error(p, track_error(e, s.units)),
    };
    let sheet = [modes(p, ui), widgets::note(p, hint).font(theme::small()), changes(p, ui), name(p, ui), tag(p, ui)];
    let sheet = sheet
        .into_iter()
        .chain(
            (!d.tags.is_empty() || !known.is_empty()).then(|| row().key("tags").flex_wrap().gap(4.0).children(tags).children(suggestions)),
        )
        .chain([closed(p, d.closed), summary])
        .chain(actions(s, p));
    over_sheet(p, map, sheet)
}

/// `map` over a sheet, which takes what it needs of less than half the height and scrolls.
pub fn over_sheet(p: &Palette, map: El, sheet: impl IntoIterator<Item = El>) -> El {
    let sheet = col().max_h_frac(0.45).gap(12.0).padding(GAP).scroll(ScrollSpec::default()).scroll_margin(GAP).children(sheet).key("sheet");
    col().grow(1.0).min_h(0.0).child(map).child(widgets::rule(p)).child(sheet)
}

/// A sheet's, less tall.
pub fn button(p: &Palette, kind: Kind, label: String) -> El {
    widgets::face(p, kind, label, theme::choice(), SMALL_GAP)
}

/// Side by side, as wide as each other while their words fit, else on more lines.
pub fn buttons(buttons: impl IntoIterator<Item = El>) -> El {
    row().flex_wrap().gap(SMALL_GAP).children(buttons.into_iter().map(|b| b.grow(1.0).flex_basis(0.0)))
}

fn modes(p: &Palette, ui: &Ui) -> El {
    let (draw, sectors) = ((Mode::Draw, t!("mode-draw")), (Mode::Sector, t!("mode-sectors")));
    let modes = match ui.draft.closed {
        true => vec![draw, (Mode::Start, t!("mode-gate")), sectors],
        false => vec![draw, (Mode::Start, t!("mode-start")), (Mode::Finish, t!("mode-finish")), sectors],
    };
    buttons(modes.into_iter().map(|(mode, label)| {
        let kind = if mode == ui.mode { Kind::Primary } else { Kind::Secondary };
        let button = button(p, kind, label).checked(mode == ui.mode);
        button.on_press(move |s: &mut State| (s.editor.mode, s.editor.selected) = (mode, None))
    }))
}

fn changes(p: &Palette, ui: &Ui) -> El {
    let delete = ui.selected.map(|i| {
        button(p, Kind::Stop, t!("delete-point")).key("delete-point").on_press(move |s: &mut State| {
            let mut d = s.editor.draft.clone();
            d.remove(i);
            s.editor.selected = None;
            s.editor.commit(d);
        })
    });
    let undo = button(p, Kind::Secondary, t!("undo")).press_if(!ui.history.is_empty(), |s: &mut State| s.editor.undo());
    let reverse = button(p, Kind::Secondary, t!("reverse"));
    let reverse = reverse.press_if(ui.draft.waypoints.len() >= 2, |s: &mut State| s.editor.reverse());
    buttons([undo, reverse].into_iter().chain(delete))
}

fn field(p: &Palette, label: String, input: El) -> El {
    let input = input.px(12.0 + BORDER).py(SMALL_GAP + BORDER).grow(1.0).min_w(0.0).label(label.as_str());
    row().gap(SMALL_GAP).items_center().child(widgets::body(p, label).color(p.muted)).child(input)
}

fn name(p: &Palette, ui: &Ui) -> El {
    field(p, t!("name"), widgets::input(p, &ui.name, "", |s| &mut s.editor.name))
}

/// A comma, Enter or leaving the field adds what's typed.
fn tag(p: &Palette, ui: &Ui) -> El {
    let input = widgets::input(p, &ui.tag, t!("tags-hint"), |s| &mut s.editor.tag)
        .on_input_change(|s: &mut State, _| {
            let ui = &mut s.editor;
            if let Some((done, rest)) = ui.tag.text.rsplit_once(',') {
                ui.draft.add_tags(done);
                let rest = rest.to_string();
                ui.tag.amend_text(rest);
            }
        })
        .on_submit(|s: &mut State, _| s.editor.add_tag())
        .on_focus_change(|s: &mut State, focused, _| {
            if !focused {
                s.editor.add_tag();
            }
        });
    field(p, t!("tags"), input)
}

fn closed(p: &Palette, closed: bool) -> El {
    widgets::checkbox(p, t!("closed-loop"), closed).on_press(move |s: &mut State| {
        let ui = &mut s.editor;
        ui.set(Draft { closed: !closed, ..ui.draft.clone() });
        if ui.mode == Mode::Finish {
            ui.mode = Mode::Start;
        }
    })
}

/// Save, close and delete.
fn actions(s: &State, p: &Palette) -> Vec<El> {
    let (ui, d) = (&s.editor, &s.editor.draft);
    let timing = |id| s.recorder.recording() && matches!(&s.recorder.run, Some(Run { track: Some(t), .. }) if t.uuid == id);
    // Its gates can't move, nor it go, while it's being recorded.
    let live = d.uuid.is_some_and(timing);
    let moved = || matches!(&ui.original, Some(o) if d.waypoints.len() >= 2 && !o.same_geometry(&d.builder(false)));
    let savable = !ui.busy && ui.built.is_ok() && !ui.name.text.trim().is_empty() && !(live && moved());
    let close = if d.uuid.is_some() { t!("cancel") } else { t!("discard") };
    let close = button(p, Kind::Secondary, close).press_if(!ui.busy, |s: &mut State| {
        leave(s, if s.editor.draft.uuid.is_some() { Route::Tracks } else { Route::Import });
    });
    let mut actions = Vec::new();
    actions.extend(ui.error.map(|e| widgets::error(p, e()).key("error")));
    actions.extend(live.then(|| widgets::note(p, t!("live-track-locked")).font(theme::small()).key("locked")));
    actions.push(buttons([button(p, Kind::Primary, t!("save-track")).press_if(savable, save), close]));
    actions.extend(d.uuid.map(|id| {
        let section = widgets::section(p);
        let Some(count) = ui.deleting else {
            return section.child(button(p, Kind::Secondary, t!("delete-track")).press_if(!live && !ui.busy, move |s: &mut State| {
                let on_it = s.recordings.iter().filter(|r| r.session.as_ref().is_some_and(|s| s.track_id == id));
                s.editor.deleting = Some(on_it.count());
            }));
        };
        let delete = button(p, Kind::Stop, t!("delete-track")).press_if(!live && !ui.busy, move |s: &mut State| {
            store(s, || t!("delete-failed"), move |storage| storage.delete_track(id));
        });
        let keep = button(p, Kind::Secondary, t!("keep-track")).on_press(|s: &mut State| s.editor.deleting = None);
        section.child(widgets::error(p, t!("delete-warning", count: count))).child(delete).child(keep)
    }));
    actions
}

fn save(s: &mut State) {
    let ui = &mut s.editor;
    ui.add_tag();
    ui.draft.name = ui.name.text.clone();
    let track = ui.draft.builder(false);
    store(s, || t!("save-failed"), move |storage| storage.put_track(&track));
}

/// Goes on to `r`, from where back leads to what was before the editor: there's nothing left to edit in it.
fn leave(s: &mut State, r: Route) {
    s.back();
    s.push(r);
}

/// Makes `change` off the UI thread, as it may time every recording again; then shows the tracks, or that it `failed`.
fn store(s: &mut State, failed: fn() -> String, change: impl FnOnce(&Storage) -> Option<()> + Send + 'static) {
    s.editor.busy = true;
    let storage = s.storage.clone();
    let work = async move {
        change(&storage)?;
        let tracks = storage.tracks();
        Drawing::prepare(&tracks);
        Some((tracks, storage.recordings()))
    };
    bg::run(work, move |s, done| {
        // Not if it was left meanwhile, for another track or not.
        let here = mem::take(&mut s.editor.busy) && matches!(s.route(), Route::NewTrack | Route::EditTrack(_));
        match done {
            Some(done) => {
                (s.saved_tracks, s.recordings) = done;
                if here {
                    leave(s, Route::Tracks);
                }
            }
            None if here => s.editor.error = Some(failed),
            None => {}
        }
    });
}

/// Why a track doesn't build, for the user.
fn track_error(e: &TrackBuildError, units: Units) -> String {
    match *e {
        TrackBuildError::TooFewWaypoints => t!("too-few-waypoints"),
        TrackBuildError::PlacementOffTrack { distance } => t!("placement-off-track", distance: units.length(distance)),
        TrackBuildError::PlacementBeyondTrack { overshoot } => t!("placement-beyond-track", distance: units.length(overshoot)),
        TrackBuildError::FinishBeforeStart => t!("finish-before-start"),
        TrackBuildError::SectorOutsideTrack { .. } => t!("sector-outside"),
    }
}

/// Saved track `i` in the editor.
fn saved(s: &mut State, i: usize) {
    let id = s.saved_tracks[i].uuid;
    s.show(Route::EditTrack(id));
    s.editor = Ui::load(&s.storage, id);
}

fn failing(s: &mut State, e: TrackBuildError) {
    saved(s, 0);
    s.editor.built = Err(e);
}

pub const SCENES: &[Scene] = &[
    ("editor", |s| saved(s, 0)),
    ("editor-selected", |s| {
        saved(s, 0);
        s.editor.map(MapEvent::Drag(8, s.editor.draft.waypoints[8]));
        s.editor.selected = Some(8);
    }),
    ("editor-gate", |s| {
        saved(s, 0);
        s.editor.mode = Mode::Start;
    }),
    ("editor-sectors", |s| {
        saved(s, 0);
        s.editor.mode = Mode::Sector;
    }),
    ("editor-open", |s| saved(s, 1)),
    ("editor-finish", |s| {
        saved(s, 1);
        s.editor.mode = Mode::Finish;
    }),
    ("editor-new", |s| s.show(Route::NewTrack)),
    ("editor-off-track", |s| failing(s, TrackBuildError::PlacementOffTrack { distance: 42.0 })),
    ("editor-beyond-track", |s| failing(s, TrackBuildError::PlacementBeyondTrack { overshoot: 42.0 })),
    ("editor-finish-first", |s| failing(s, TrackBuildError::FinishBeforeStart)),
    ("editor-sector-outside", |s| {
        saved(s, 1);
        s.editor.mode = Mode::Finish;
        s.editor.map(MapEvent::TapMarker(2));
    }),
    ("editor-delete", |s| {
        saved(s, 0);
        s.editor.deleting = Some(2);
    }),
    ("editor-failed", |s| {
        saved(s, 0);
        s.editor.error = Some(|| t!("save-failed"));
    }),
    ("editor-locked", |s| {
        super::live::timed(s);
        s.push(Route::EditTrack(s.saved_tracks[0].uuid));
    }),
    ("editor-missing", |s| s.show(Route::EditTrack(Uuid::nil()))),
];

#[cfg(test)]
mod tests {
    use chrono::{TimeDelta, Utc};
    use rune::{App, Ime, Key, Runtime, TouchPhase, encode_png_rgba8, tooling::HeadlessStepperConfig};
    use traced_core::{gps::GPSFix, recorder::RecordingSummary, track::Waypoint};

    use super::*;
    use crate::{prefs::Language, test, tracks::PRESETS};

    fn frames(rt: &mut Runtime<State>) {
        (0..3).for_each(|_| _ = rt.frame(1.0 / 60.0));
    }

    fn rect(rt: &Runtime<State>, key: &str) -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect
    }

    fn middle([x, y, w, h]: [f32; 4]) -> [f32; 2] {
        [x + w / 2.0, y + h / 2.0]
    }

    fn drag(rt: &mut Runtime<State>, [x, y]: [f32; 2], [dx, dy]: [f32; 2]) {
        rt.touch(1, TouchPhase::Started, x, y, rt.clock());
        for i in 1..=4 {
            rt.frame(1.0 / 60.0);
            let k = i as f32 / 4.0;
            rt.touch(1, TouchPhase::Moved, x + dx * k, y + dy * k, rt.clock());
        }
        rt.touch(1, TouchPhase::Ended, x + dx, y + dy, rt.clock());
        frames(rt);
    }

    fn tap(rt: &mut Runtime<State>, at: [f32; 2]) {
        drag(rt, at, [0.0; 2]);
    }

    fn tap_point(rt: &mut Runtime<State>, i: usize) {
        let at = middle(rect(rt, &format!("point-{i}")));
        tap(rt, at);
    }

    /// Clicks what's in the sheet, scrolling it there.
    fn click(rt: &mut Runtime<State>, role: &str, label: &str) {
        let (_, at) = (frames(rt), rt.elements().into_iter().find(|e| e.role == role && e.label.as_deref() == Some(label)));
        let ([x, y], [_, at]) = (middle(rect(rt, "sheet")), middle(at.unwrap_or_else(|| panic!("no {label}")).rect));
        rt.wheel(x, y, y - at);
        frames(rt);
        rt.click_by_role(role, label);
        frames(rt);
    }

    fn press(rt: &mut Runtime<State>, label: &str) {
        click(rt, "button", label);
    }

    fn type_in(rt: &mut Runtime<State>, field: &str, words: &str) {
        click(rt, "textbox", field);
        rt.ime(Ime::Commit(words.into()));
        frames(rt);
    }

    fn disabled(rt: &Runtime<State>, label: &str) -> bool {
        rt.elements().into_iter().find(|e| e.role == "button" && e.label.as_deref() == Some(label)).unwrap().disabled
    }

    fn says(rt: &Runtime<State>, words: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_deref() == Some(words))
    }

    fn save(rt: &mut Runtime<State>) {
        press(rt, "Save track");
        test::until(rt, |s| *s.route() == Route::Tracks);
    }

    fn open(rt: &mut Runtime<State>, id: Uuid) {
        rt.update(|s, _| s.push(Route::EditTrack(id)));
        frames(rt);
    }

    /// Saved track `i` open in the editor.
    fn opened(i: usize) -> Runtime<State> {
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        let id = rt.state.saved_tracks[i].uuid;
        open(&mut rt, id);
        rt
    }

    #[test]
    fn a_loop_is_drawn_saved_reopened_and_deleted() {
        let mut rt = test::app();
        rt.state.show(Route::NewTrack);
        frames(&mut rt);
        rt.state.editor.map.follow(Some(Waypoint::new(5.97, 49.547)));
        frames(&mut rt);
        assert!(disabled(&rt, "Save track") && says(&rt, "Tap the map to add at least two waypoints."));
        for at in [[100.0, 150.0], [300.0, 150.0], [300.0, 300.0], [100.0, 300.0]] {
            tap(&mut rt, at);
        }
        assert_eq!(rt.state.editor.draft.waypoints.len(), 4);
        click(&mut rt, "checkbox", "Closed loop, timed in laps");
        press(&mut rt, "Gate");
        tap_point(&mut rt, 1);
        press(&mut rt, "Sectors");
        tap_point(&mut rt, 3);
        tap(&mut rt, [200.0, 220.0]);
        assert!(disabled(&rt, "Save track"), "it has no name");
        type_in(&mut rt, "Name", "Back yard");
        type_in(&mut rt, "Tags", "Kart,quick");
        assert_eq!((rt.state.editor.draft.tags.as_slice(), &*rt.state.editor.tag.text), (&["kart".into()][..], "quick"));
        rt.key(Key::Enter.into());
        frames(&mut rt);
        type_in(&mut rt, "Tags", "wet");
        save(&mut rt);

        let track = rt.state.saved_tracks.last().unwrap().clone();
        assert_eq!((track.name.as_str(), &track.tags[..]), ("Back yard", &["kart", "quick", "wet"].map(String::from)[..]));
        assert_eq!((track.waypoints.len(), track.sectors().count()), (4, 2));
        let id = track.uuid;
        open(&mut rt, id);
        let draft = rt.state.editor.draft.clone();
        assert_eq!((draft.closed, draft.start, draft.sectors.clone()), (true, 1, [3].into()));

        let at = middle(rect(&rt, "point-0"));
        drag(&mut rt, at, [20.0, 30.0]);
        assert!(rt.state.editor.draft.waypoints[0] != draft.waypoints[0]);
        tap_point(&mut rt, 2);
        press(&mut rt, "Delete point");
        assert_eq!(rt.state.editor.draft.waypoints.len(), 3);
        press(&mut rt, "+ karting");
        press(&mut rt, "wet ×");
        press(&mut rt, "Undo");
        press(&mut rt, "Undo");
        assert!(rt.state.editor.draft.waypoints == draft.waypoints && disabled(&rt, "Undo"));
        assert_eq!(rt.state.editor.draft.tags, ["kart", "quick", "karting"], "tags aren't undone");

        press(&mut rt, "Delete track");
        assert!(says(&rt, "Deletes the track."));
        press(&mut rt, "Keep track");
        press(&mut rt, "Delete track");
        press(&mut rt, "Delete track");
        test::until(&mut rt, |s| *s.route() == Route::Tracks);
        assert!(rt.state.storage.load_spec(id).is_none() && rt.state.saved_tracks.iter().all(|t| t.uuid != id));
    }

    /// Long ones take a while, for each track: not on the UI thread.
    #[test]
    fn a_save_comes_back_with_the_drawings_done() {
        let mut rt = opened(0);
        let was = rt.state.saved_tracks[0].clone();
        super::save(&mut rt.state);
        let wait = || std::thread::sleep(std::time::Duration::from_millis(10));
        assert!((0..300).any(|_| bg::drain(&mut rt.state) || (wait(), false).1));
        let tracks = &rt.state.saved_tracks;
        assert!(!Arc::ptr_eq(&was, &tracks[0]) && tracks.iter().all(|t| Drawing::kept(t).is_some()));
    }

    #[test]
    fn back_after_saving_deleting_or_closing_skips_the_editor() {
        let mut rt = test::app();
        for (id, ends) in [
            (None, vec!["Save track"]),
            (None, vec!["Discard"]),
            (Some(0), vec!["Save track"]),
            (Some(0), vec!["Cancel"]),
            (Some(1), vec!["Delete track"; 2]),
        ] {
            let id = id.map(|i: usize| PRESETS[i].track.uuid());
            rt.update(|s, _| {
                s.show(Route::Import);
                match id {
                    Some(id) => s.push(Route::EditTrack(id)),
                    None => {
                        s.push(Route::RecordTrack);
                        edit(s, Draft { uuid: None, ..Draft::from_spec(&PRESETS[0].track) });
                    }
                }
            });
            frames(&mut rt);
            for &end in &ends {
                press(&mut rt, end);
            }
            test::until(&mut rt, |s| matches!(s.route(), Route::Tracks | Route::Import));
            if *rt.state.route() == Route::Tracks {
                rt.key(Key::Escape.into());
                frames(&mut rt);
            }
            assert_eq!(*rt.state.route(), Route::Import, "{ends:?}");
        }
        assert_eq!(rt.state.saved_tracks.len(), 2, "one saved, one deleted");
    }

    /// Saves a recording of 130 s round `track` at 72 km/h.
    fn drive(s: &mut State, track: &Arc<Track>) {
        let from = Utc::now();
        let (id, mut journal) = s.storage.begin(from, Some(track)).unwrap();
        let fix = |i: i32| {
            let at = track.point_at((f64::from(i) * 20.0).rem_euclid(track.length()));
            GPSFix {
                latitude: at.y(),
                longitude: at.x(),
                speed_ms: 20.0,
                timestamp: from + TimeDelta::seconds(i.into()),
                ..Default::default()
            }
        };
        let fixes: Vec<_> = (0..130).map(fix).inspect(|&fix| journal.on_fix(fix)).collect();
        s.storage.finish(id, &RecordingSummary::replay(from, fixes, Vec::new(), Some(track.clone())));
        s.recordings = s.storage.recordings();
    }

    #[test]
    fn moving_a_gate_times_its_recordings_again() {
        let mut rt = opened(0);
        let track = rt.state.saved_tracks[0].clone();
        drive(&mut rt.state, &track);
        let laps = |s: &State| format!("{:?}", s.recordings[0].session.as_ref().unwrap().laps());
        let before = laps(&rt.state);
        press(&mut rt, "Gate");
        tap_point(&mut rt, 20);
        save(&mut rt);
        assert_ne!(laps(&rt.state), before);
        assert_eq!(*rt.state.saved_tracks[0].tags, *track.tags);

        open(&mut rt, track.uuid);
        press(&mut rt, "Delete track");
        assert!(says(&rt, "Deletes the track and its recording."));
        press(&mut rt, "Delete track");
        test::until(&mut rt, |s| *s.route() == Route::Tracks);
        assert!(rt.state.recordings.is_empty());
    }

    #[test]
    fn its_gates_are_locked_while_it_records() {
        let mut rt = opened(0);
        rt.update(|s, _| super::super::live::timed(s));
        open(&mut rt, PRESETS[0].track.uuid());
        assert!(disabled(&rt, "Delete track") && !disabled(&rt, "Save track"), "its name can change");
        press(&mut rt, "Gate");
        tap_point(&mut rt, 20);
        assert!(disabled(&rt, "Save track"));
        press(&mut rt, "Undo");
        assert!(!disabled(&rt, "Save track"));
        // Another track isn't.
        open(&mut rt, PRESETS[1].track.uuid());
        assert!(!disabled(&rt, "Delete track"));
    }

    #[test]
    fn an_open_track_reverses_and_keeps_its_gates_in_order() {
        let mut rt = opened(1);
        let was = rt.state.editor.draft.clone();
        press(&mut rt, "Reverse");
        let d = &rt.state.editor.draft;
        assert!(d.waypoints[0] == *was.waypoints.last().unwrap() && d.start < d.finish);
        press(&mut rt, "Finish");
        click(&mut rt, "checkbox", "Closed loop, timed in laps");
        assert!(rt.state.editor.mode == Mode::Start, "a loop has no finish");
    }

    #[test]
    fn leaving_drops_what_isnt_saved() {
        let mut rt = opened(0);
        let was = rt.state.editor.draft.clone();
        press(&mut rt, "Reverse");
        // What the phone changes meanwhile doesn't.
        rt.set_system_text_scale(1.3);
        rt.set_languages(["pt-PT"]);
        frames(&mut rt);
        assert!(rt.state.editor.draft != was);
        rt.key(Key::Escape.into());
        frames(&mut rt);
        assert_eq!(*rt.state.route(), Route::Tracks);
        open(&mut rt, was.uuid.unwrap());
        assert!(rt.state.editor.draft == was);
        press(&mut rt, "Cancelar");
        assert_eq!(*rt.state.route(), Route::Tracks);
        open(&mut rt, Uuid::nil());
        assert!(says(&rt, "Pista não encontrada."));
    }

    #[test]
    fn a_failed_save_says_so_and_loses_nothing() {
        let mut rt = opened(0);
        rt.state.storage = Storage::default();
        press(&mut rt, "Reverse");
        press(&mut rt, "Save track");
        test::until(&mut rt, |s| s.editor.error.is_some());
        frames(&mut rt);
        assert!(says(&rt, "Couldn't save the track.") && !disabled(&rt, "Save track"));
        assert_eq!((rt.state.editor.history.len(), rt.state.saved_tracks.len()), (1, 2));
    }

    #[test]
    fn the_keyboard_covers_neither_the_field_nor_its_label() {
        for size in [(412.0, 915.0), (360.0, 640.0)] {
            for field in ["Name", "Tags"] {
                let mut rt = test::app_at(size, true);
                saved(&mut rt.state, 0);
                frames(&mut rt);
                let point = |rt: &Runtime<State>| {
                    let ([x, y], [mx, my]) = (middle(rect(rt, "point-0")), middle(rect(rt, "map")));
                    [(x - mx).round(), (y - my).round()]
                };
                let was = point(&rt);
                let sheet = rect(&rt, "sheet");
                rt.wheel(200.0, middle(sheet)[1], -60.0);
                frames(&mut rt);
                rt.click_by_role("textbox", field);
                for i in 1..=10 {
                    rt.set_keyboard_inset(27.0 * i as f32);
                    rt.frame(1.0 / 60.0);
                }
                for _ in 0..60 {
                    rt.frame(1.0 / 60.0);
                }
                let [_, top, _, h] = rect(&rt, "sheet");
                assert!(top + h <= size.1 - 270.0 + 0.5);
                for e in rt
                    .elements()
                    .iter()
                    .filter(|e| e.role == "textbox" && e.label.as_deref() == Some(field) || e.text.as_deref() == Some(field))
                {
                    assert!(e.rect[1] >= top && e.rect[1] + e.rect[3] <= top + h, "{size:?} {field}: {:?} in {top}+{h}", e.rect);
                }
                assert_eq!(point(&rt), was);
                rt.set_keyboard_inset(0.0);
                frames(&mut rt);
                assert_eq!(point(&rt), was);
            }
        }
    }

    /// `cargo test -p app editor::tests::snaps -- --ignored`: what the CLI can't, the sheet further down and the keyboard.
    #[test]
    #[ignore = "renders the scenes to look at"]
    fn snaps() {
        let snap = |name: &str, scene, scroll: f32, keyboard, small, language| {
            let (w, h) = if small { (360.0, 640.0) } else { (412.0, 915.0) };
            let config = HeadlessStepperConfig::default().size(w, h).scale(2.0).dark(!small).scene(scene);
            let mut stepper = App::new(crate::spec()).headless_stepper(config).unwrap();
            stepper.state_mut().language = language;
            stepper.state_mut().editor.name.focused = keyboard > 0.0;
            for i in 0..90 {
                stepper.step_frame().unwrap();
                let rt = stepper.runtime_mut();
                if i == 5 {
                    let y = middle(rect(rt, "sheet"))[1];
                    rt.wheel(200.0, y, -scroll);
                    rt.set_keyboard_inset(keyboard);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let frame = stepper.step_and_read_rgba().unwrap().0;
            let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/snaps");
            std::fs::create_dir_all(dir).unwrap();
            let size = if small { "small" } else { "tall" };
            std::fs::write(format!("{dir}/editor-{name}-{size}.png"), encode_png_rgba8(frame.width, frame.height, &frame.bytes).unwrap())
                .unwrap();
        };
        for (small, language) in [(false, Language::English), (true, Language::Portuguese)] {
            snap("keyboard", "editor", 0.0, 270.0, small, language);
            for scene in ["editor", "editor-delete", "editor-locked", "editor-failed"] {
                snap(&format!("{scene}-end"), scene, 2000.0, 0.0, small, language);
            }
        }
    }
}
