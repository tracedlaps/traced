//! The track editor, for a new, recorded, imported or saved track: the map, and a sheet to draw, place gates, name and
//! tag it. A finger can draw all of it, and what's drawn can move onto the road under it. `Draft` has the rules.

use std::{collections::BTreeSet, mem, sync::Arc};

use rune::{Cx, El, LiveText, ScrollSpec, TextEdit, col, el, row, text};
use tokio::task::spawn_blocking;
use traced_core::track::{Track, TrackBuildError, TrackBuilder, Waypoint, trace};
use uuid::Uuid;

use crate::{
    bg,
    draft::{Draft, Mode},
    map::{self, Map, MapEvent, Options, View},
    recorder::Run,
    scenes::Scene,
    state::{Route, State},
    storage::Storage,
    theme::{self, BORDER, CLEAR, GAP, ICON, MAX_W, Palette, RADIUS, SIDE, SMALL_GAP, TOUCH, theme},
    track_view::Drawing,
    units::Units,
    widgets::{self, Kind, Press, icons},
};

/// What takes the sheet's place.
enum Tool {
    /// Drawing with a finger: each line's waypoints.
    Free(Vec<Vec<Waypoint>>),
    /// Asking for the roads; a reply matches only the one that asked.
    Finding(Arc<()>),
    Aligned(Box<Alignment>),
    Unaligned(Unaligned),
}

/// The draft on its road, to keep or not.
struct Alignment {
    draft: Draft,
    typical_m: f64,
    most_m: f64,
    drawn: Option<Arc<Track>>,
}

/// Why it isn't on one.
enum Unaligned {
    NoRoad,
    TooLong,
    Failed(String),
}

pub struct Ui {
    /// Its name is in `name` until it's saved.
    pub draft: Draft,
    /// As it was opened, to tell whether its gates moved.
    original: Option<TrackBuilder>,
    /// Earlier drafts, for undo; the name and tags aren't undone.
    history: Vec<Draft>,
    mode: Mode,
    tool: Option<Tool>,
    /// How long what's drawn with a finger is.
    length: LiveText,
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
            tool: None,
            length: LiveText::new(""),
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
        self.drawn = self.built.as_ref().ok().cloned().or_else(|| bare(&draft));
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
            (MapEvent::Drawing | MapEvent::Drawn, _) => return,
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

/// `draft` with gates on its ends only.
fn bare(draft: &Draft) -> Option<Arc<Track>> {
    (draft.waypoints.len() >= 2).then(|| draft.builder(true).build().ok()).flatten().map(Arc::new)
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
    if let Some(tool) = &ui.tool {
        return tooled(s, p, widgets::wide(cx), tool);
    }
    let view = View {
        points: d.waypoints.clone(),
        classes: (0..d.waypoints.len()).map(|i| d.class(i, ui.selected == Some(i))).collect(),
        closed: d.closed,
        midpoints: ui.mode == Mode::Draw,
        inert: false,
        overlay: ui.drawn.clone(),
    };
    let map = map::map(p, &ui.map, &view, Options::default(), |s| &mut s.editor.map, |s, e| s.editor.map(e));
    let map = over_map(ui, map, tools(p, ui));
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
        Mode::Draw => t!("hint-tap"),
        Mode::Sector => t!("hint-sectors"),
        _ => t!("hint-gate"),
    };
    let summary = match &ui.built {
        Ok(track) => widgets::small(p, s.units.track(track)),
        Err(e) => widgets::error(p, track_error(e, s.units)).font(theme::small()),
    };
    let sheet = [modes(p, ui), widgets::small(p, hint), name(p, ui)];
    let sheet = sheet
        .into_iter()
        .chain([row().key("tags").flex_wrap().items_center().gaps(0.0, 6.0).children(tags).children(suggestions).child(tag(p, ui))])
        .chain([closed(p, d.closed, summary)])
        .chain(actions(s, p));
    over_sheet(p, widgets::wide(cx), map, sheet)
}

/// `map` over a sheet, which takes what it needs of half the height, or beside it where it's `wide`; the sheet scrolls.
pub fn over_sheet(p: &Palette, wide: bool, map: El, sheet: impl IntoIterator<Item = El>) -> El {
    let sheet = col().gap(12.0).padding(GAP).scroll(ScrollSpec::default()).scroll_margin(GAP).children(sheet).key("sheet");
    let (all, line, sheet) = match wide {
        true => (row(), el().w(1.0).fill(p.line), sheet.w_frac(0.46).max_w(MAX_W).shrink_by(0.0)),
        false => (col(), widgets::rule(p), sheet.max_h_frac(0.5).pb(28.0)),
    };
    all.grow(1.0).min_h(0.0).child(map).child(line).child(sheet)
}

/// A sheet's, less tall.
pub fn button(p: &Palette, kind: Kind, label: String) -> El {
    widgets::button(p, kind, label).min_h(52.0)
}

/// Side by side, as wide as each other while their words fit, else on more lines.
pub fn buttons(buttons: impl IntoIterator<Item = El>) -> El {
    row().flex_wrap().gap(SMALL_GAP).children(buttons.into_iter().map(|b| b.grow(1.0).flex_basis(0.0)))
}

/// `map` with `tools` over its bottom left corner, clear of its own.
fn over_map(ui: &Ui, map: El, tools: Vec<El>) -> El {
    let clear = if ui.map.tall() { 68.0 } else { 172.0 };
    let tools = ui.map.roomy().then(|| row().flex_wrap().gap(SMALL_GAP).pin(Some(12.0), None, Some(clear), Some(24.0)).children(tools));
    col().grow(1.0).min_h(0.0).child(map).children(tools)
}

/// A button over the map, with its name where there's room.
fn named(p: &Palette, ui: &Ui, d: &str, label: String) -> El {
    if !ui.map.tall() {
        return map::float_icon(p, d, label);
    }
    let words = text(label.clone()).font(theme::choice()).color(p.fg);
    let face = map::float(p, row()).center().gap(SMALL_GAP).min_h(SIDE).px(14.0).role("button").label(label).press_scale(0.97);
    face.child(widgets::icon(d, 22.0, p.fg)).child(words)
}

fn modes(p: &Palette, ui: &Ui) -> El {
    let (draw, sectors) = ((Mode::Draw, t!("mode-draw")), (Mode::Sector, t!("mode-sectors")));
    let modes = match ui.draft.closed {
        true => vec![draw, (Mode::Start, t!("mode-gate")), sectors],
        false => vec![draw, (Mode::Start, t!("mode-start")), (Mode::Finish, t!("mode-finish")), sectors],
    };
    widgets::choices(p, modes, ui.mode, |s, mode| (s.editor.mode, s.editor.selected) = (mode, None))
}

/// What there is to do to the waypoints in this mode.
fn tools(p: &Palette, ui: &Ui) -> Vec<El> {
    let undo = map::float_icon(p, icons::UNDO, t!("undo")).press_if(!ui.history.is_empty(), |s: &mut State| s.editor.undo());
    let some = ui.draft.waypoints.len() >= 2;
    if let Some(i) = ui.selected {
        let delete =
            map::float(p, row()).fill(p.stop).center().gap(SMALL_GAP).min_h(SIDE).px(14.0).role("button").label(t!("delete-point"));
        let delete = delete.child(widgets::icon(icons::TRASH, 22.0, p.on_stop));
        let delete =
            delete.children(ui.map.tall().then(|| text(t!("delete-point")).font(theme::choice()).color(p.on_stop))).key("delete-point");
        let delete = delete.on_press(move |s: &mut State| {
            let mut d = s.editor.draft.clone();
            d.remove(i);
            s.editor.selected = None;
            s.editor.commit(d);
        });
        return vec![undo, delete];
    }
    if ui.mode != Mode::Draw {
        return vec![undo, map::float_icon(p, icons::SWAP, t!("reverse")).press_if(some, |s: &mut State| s.editor.reverse())];
    }
    let free = named(p, ui, icons::SCRIBBLE, t!("free-draw")).on_press(|s: &mut State| s.editor.free());
    vec![undo, free, named(p, ui, icons::MAGNET, t!("align")).press_if(some, find_road)]
}

impl Ui {
    /// Starts drawing with a finger, on from the end of what's there.
    fn free(&mut self) {
        self.tool = Some(Tool::Free(Vec::new()));
        self.length.set("");
        self.sketched();
    }

    /// Shows the lines drawn so far, after the waypoints there were.
    fn sketched(&mut self) {
        let Some(Tool::Free(lines)) = &self.tool else { return };
        self.map.draw(self.draft.waypoints.iter().chain(lines.iter().flatten()).copied());
    }

    fn close(&mut self) {
        self.tool = None;
        self.map.draw([]);
    }
}

/// The line under a finger as it goes, and its waypoints once it's lifted.
fn sketch(s: &mut State, e: MapEvent) {
    let ui = &mut s.editor;
    let stroke = ui.map.stroke();
    let Some(Tool::Free(lines)) = &mut ui.tool else { return };
    if e == MapEvent::Drawn {
        lines.push(trace::drawn(&stroke, ui.map.precision()));
        ui.sketched();
    }
    measure(s, if e == MapEvent::Drawing { &stroke } else { &[] });
}

/// Says how long the track is with `stroke` at its end.
fn measure(s: &mut State, stroke: &[Waypoint]) {
    let Some(Tool::Free(lines)) = &s.editor.tool else { return };
    let line: Vec<_> = s.editor.draft.waypoints.iter().chain(lines.iter().flatten()).chain(stroke).copied().collect();
    s.editor.length.set(s.units.length(trace::length(&line)));
}

/// Asks for the roads around the draft, and moves it onto them.
fn find_road(s: &mut State) {
    let wanted = Arc::new(());
    s.editor.tool = Some(Tool::Finding(wanted.clone()));
    // Tests and snapshots don't ask.
    if crate::tooling() {
        return;
    }
    let draft = s.editor.draft.clone();
    let work = async move {
        match map::roads(&draft.waypoints).await {
            None => Err(Unaligned::TooLong),
            Some(Err(e)) => Err(Unaligned::Failed(e)),
            Some(Ok(roads)) => {
                let aligned = spawn_blocking(move || draft.aligned(&roads)).await;
                aligned.map_err(|e| Unaligned::Failed(e.to_string()))?.ok_or(Unaligned::NoRoad)
            }
        }
    };
    bg::run(work, move |s, reply| {
        if matches!(&s.editor.tool, Some(Tool::Finding(w)) if Arc::ptr_eq(w, &wanted)) {
            aligned(s, reply);
        }
    });
}

fn aligned(s: &mut State, reply: Result<(Draft, f64, f64), Unaligned>) {
    let ui = &mut s.editor;
    ui.tool = Some(match reply {
        Ok((draft, typical_m, most_m)) => {
            let was = &ui.draft.waypoints;
            ui.map.dot(was.iter().chain(was.first().filter(|_| ui.draft.closed)).copied());
            let drawn = draft.build().ok().map(Arc::new).or_else(|| bare(&draft));
            Tool::Aligned(Box::new(Alignment { draft, typical_m, most_m, drawn }))
        }
        Err(e) => Tool::Unaligned(e),
    });
}

/// The map and sheet while a `tool` is used.
fn tooled(s: &State, p: &'static Palette, wide: bool, tool: &Tool) -> El {
    let (ui, free) = (&s.editor, matches!(tool, Tool::Free(_)));
    let (points, closed, overlay) = match tool {
        Tool::Free(lines) => (ui.draft.waypoints.iter().chain(lines.iter().flatten()).copied().collect(), false, None),
        Tool::Aligned(a) => (a.draft.waypoints.clone(), a.draft.closed, a.drawn.clone()),
        _ => (ui.draft.waypoints.clone(), ui.draft.closed, ui.drawn.clone()),
    };
    let count = points.len();
    let view = View { classes: vec!["waypoint".into(); count], points, closed, midpoints: false, inert: true, overlay };
    let options = Options { search: false, locate: free, draw: free, column: false };
    let map = map::map(p, &ui.map, &view, options, |s| &mut s.editor.map, sketch);
    let cancel = button(p, Kind::Secondary, t!("cancel")).on_press(|s: &mut State| s.editor.close());
    let (undo, sheet) = match tool {
        Tool::Free(lines) => {
            let undo = map::float_icon(p, icons::UNDO, t!("undo")).press_if(!lines.is_empty(), |s: &mut State| {
                if let Some(Tool::Free(lines)) = &mut s.editor.tool {
                    lines.pop();
                }
                s.editor.sketched();
                measure(s, &[]);
            });
            let length = text("").font(theme::number_to(52.0, 700.0, 64.0)).color(p.fg).live_text_reflow(&ui.length);
            let about =
                col().gap(2.0).child(widgets::small(p, t!("drawn-so-far"))).child(widgets::small(p, t!("waypoint-count", count: count)));
            let done = button(p, Kind::Primary, t!("guide-done")).press_if(!lines.is_empty(), |s: &mut State| {
                let ui = &mut s.editor;
                if let Some(Tool::Free(lines)) = ui.tool.take() {
                    let mut d = ui.draft.clone();
                    d.extend(lines.concat());
                    ui.commit(d);
                }
                ui.close();
            });
            let so_far = (count > 0).then(|| row().flex_wrap().items_center().gaps(4.0, GAP).child(length).child(about));
            let sheet = so_far.into_iter().chain([widgets::body(p, t!("free-draw-hint")), ends(cancel, done)]);
            (vec![undo], sheet.collect())
        }
        Tool::Finding(_) => (Vec::new(), vec![widgets::h2(p, t!("align-title")), widgets::body(p, t!("align-finding")), cancel]),
        Tool::Unaligned(why) => {
            let why = match why {
                Unaligned::NoRoad => t!("align-none"),
                Unaligned::TooLong => t!("align-too-long"),
                Unaligned::Failed(e) => t!("align-failed", error: e),
            };
            let again = button(p, Kind::Primary, t!("try-again")).on_press(find_road);
            (Vec::new(), vec![widgets::h2(p, t!("align-title")), widgets::error(p, why), ends(cancel, again)])
        }
        Tool::Aligned(a) => {
            let key = |mark: El, name| row().gap(6.0).items_center().child(mark).child(widgets::small(p, name));
            let dots = (0..3).map(|_| el().size(4.0, 4.0).radius(2.0).fill(p.accent));
            let keys = row()
                .gap(14.0)
                .child(key(row().gap(4.0).children(dots), t!("before")))
                .child(key(el().size(20.0, 6.0).radius(3.0).fill(p.map.light).border(1.0, p.map.dark), t!("after")));
            let title =
                row().flex_wrap().justify_between().items_center().gap(SMALL_GAP).child(widgets::h2(p, t!("align-title"))).child(keys);
            let (typical, most) = (s.units.length_to_tenth(a.typical_m), s.units.length_to_tenth(a.most_m));
            let moved = t!("align-moved", typical: typical, most: most);
            let count = t!("align-count", before: ui.draft.waypoints.len().to_string(), after: count.to_string());
            let keep = button(p, Kind::Primary, t!("keep")).on_press(|s: &mut State| {
                let ui = &mut s.editor;
                if let Some(Tool::Aligned(a)) = ui.tool.take() {
                    ui.commit(a.draft);
                }
                ui.close();
            });
            let sheet = vec![
                title,
                widgets::body(p, format!("{moved} {count}")),
                widgets::small(p, t!("align-rest")),
                ends(cancel, keep),
                widgets::small(p, t!("align-credit")),
            ];
            (Vec::new(), sheet)
        }
    };
    over_sheet(p, wide, over_map(ui, map, undo), sheet)
}

/// A way out, and the way on, a little wider.
fn ends(out: El, on: El) -> El {
    row().flex_wrap().gap(10.0).child(out.grow(1.0).flex_basis(0.0)).child(on.grow(1.4).flex_basis(0.0))
}

fn field(p: &Palette, label: String, input: El) -> El {
    let input = input.border(0.0, CLEAR).px(0.0).py(12.0).grow(1.0).min_w(0.0).label(label.as_str());
    let words = widgets::body(p, label).color(p.muted).shrink_by(0.0);
    row().gap(12.0).items_center().px(14.0).radius(RADIUS).border(1.5, p.muted).child(words).child(input)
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
    input.min_h(TOUCH).px(4.0).py(10.0).border(0.0, CLEAR).grow(1.0).flex_basis(170.0).min_w(0.0).label(t!("tags")).key("tag")
}

fn closed(p: &Palette, closed: bool, summary: El) -> El {
    widgets::check(p, t!("closed-loop"), Some(summary), closed).on_press(move |s: &mut State| {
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
    actions.extend(live.then(|| widgets::small(p, t!("live-track-locked")).key("locked")));
    let save = button(p, Kind::Primary, t!("save-track")).press_if(savable, save);
    match (d.uuid, ui.deleting) {
        (Some(id), Some(count)) => {
            let delete = button(p, Kind::Danger, t!("delete-track")).press_if(!live && !ui.busy, move |s: &mut State| {
                store(s, || t!("delete-failed"), move |storage| storage.delete_track(id));
            });
            let keep = button(p, Kind::Secondary, t!("keep-track")).on_press(|s: &mut State| s.editor.deleting = None);
            actions.push(widgets::error(p, t!("delete-warning", count: count)).key("warning"));
            actions.push(ends(keep, delete).key("deleting"));
        }
        (id, _) => {
            let bin = id.map(|id| {
                let bin = el().center().size(TOUCH, 52.0).shrink_by(0.0).radius(RADIUS).role("button").label(t!("delete-track"));
                let bin = bin.press_scale(0.9).focus_ring(BORDER, 0.0, p.fg).child(widgets::icon(icons::TRASH, ICON, p.behind));
                bin.press_if(!live && !ui.busy, move |s: &mut State| {
                    let on_it = s.recordings.iter().filter(|r| r.session.as_ref().is_some_and(|s| s.track_id == id));
                    s.editor.deleting = Some(on_it.count());
                })
            });
            actions.push(row().items_center().gap(6.0).children(bin).child(ends(close, save).grow(1.0).min_w(0.0)));
        }
    }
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
    ("editor-free", |s| {
        let line = s.saved_tracks[0].waypoints[..30].to_vec();
        s.show(Route::NewTrack);
        s.editor.free();
        if let Some(Tool::Free(lines)) = &mut s.editor.tool {
            lines.push(line);
        }
        s.editor.sketched();
        measure(s, &[]);
    }),
    ("editor-finding", |s| {
        saved(s, 0);
        s.editor.tool = Some(Tool::Finding(Arc::default()));
    }),
    ("editor-aligned", |s| {
        saved(s, 0);
        let road = s.editor.draft.waypoints.clone();
        // Drawn up to 5 m off it.
        let off = |i: usize| 4e-5 * (i as f64 * 1.7).sin();
        let drawn = road.iter().enumerate().map(|(i, w)| Waypoint::new(w.x() + off(i), w.y() - off(i + 1)));
        let draft = Draft { waypoints: drawn.collect(), ..s.editor.draft.clone() };
        s.editor.set(draft);
        let reply = s.editor.draft.aligned(&[[&road[..], &road[..1]].concat()]).ok_or(Unaligned::NoRoad);
        aligned(s, reply);
    }),
    ("editor-unaligned", |s| {
        saved(s, 1);
        aligned(s, Err(Unaligned::NoRoad));
    }),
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
        press(&mut rt, "Start");
        press(&mut rt, "Reverse");
        let d = &rt.state.editor.draft;
        assert!(d.waypoints[0] == *was.waypoints.last().unwrap() && d.start < d.finish);
        press(&mut rt, "Finish");
        click(&mut rt, "checkbox", "Closed loop, timed in laps");
        assert!(rt.state.editor.mode == Mode::Start, "a loop has no finish");
    }

    #[test]
    fn a_track_is_drawn_with_a_finger() {
        let mut rt = test::app();
        rt.state.show(Route::NewTrack);
        frames(&mut rt);
        rt.state.editor.map.follow(Some(Waypoint::new(5.97, 49.547)));
        frames(&mut rt);
        press(&mut rt, "Free draw");
        assert!(disabled(&rt, "Done") && disabled(&rt, "Undo"));
        drag(&mut rt, [100.0, 150.0], [200.0, 0.0]);
        let drawn = |rt: &Runtime<State>| match &rt.state.editor.tool {
            Some(Tool::Free(lines)) => lines.iter().map(Vec::len).collect::<Vec<_>>(),
            _ => panic!("not drawing"),
        };
        assert_eq!(drawn(&rt), [2], "straight");
        drag(&mut rt, [300.0, 160.0], [0.0, 200.0]);
        press(&mut rt, "Undo");
        assert_eq!(drawn(&rt), [2]);
        // A second finger moves the map, and takes back what the first began.
        let was = rt.state.editor.map.precision();
        rt.touch(1, TouchPhase::Started, 150.0, 250.0, rt.clock());
        rt.frame(1.0 / 60.0);
        rt.touch(1, TouchPhase::Moved, 170.0, 250.0, rt.clock());
        rt.touch(2, TouchPhase::Started, 250.0, 250.0, rt.clock());
        for i in 1..=5 {
            rt.frame(1.0 / 60.0);
            rt.touch(2, TouchPhase::Moved, 250.0 + 15.0 * i as f32, 250.0, rt.clock());
        }
        rt.touch(2, TouchPhase::Ended, 325.0, 250.0, rt.clock());
        rt.touch(1, TouchPhase::Ended, 170.0, 250.0, rt.clock());
        frames(&mut rt);
        assert!(rt.state.editor.map.precision() < was && drawn(&rt) == [2]);
        drag(&mut rt, [300.0, 160.0], [0.0, 180.0]);
        assert_eq!(drawn(&rt), [2, 2]);
        press(&mut rt, "Done");
        assert!(rt.state.editor.tool.is_none() && rt.state.editor.draft.waypoints.len() == 4);
        assert!(!rt.state.editor.length.get().is_empty());
        press(&mut rt, "Undo");
        assert!(rt.state.editor.draft.waypoints.is_empty(), "in one go");
        press(&mut rt, "Free draw");
        drag(&mut rt, [100.0, 150.0], [200.0, 0.0]);
        press(&mut rt, "Cancel");
        assert!(rt.state.editor.tool.is_none() && rt.state.editor.draft.waypoints.is_empty());
    }

    #[test]
    fn an_alignment_is_kept_or_not() {
        let mut rt = opened(0);
        let was = rt.state.editor.draft.clone();
        let road = |by: f64| {
            let mut road: Vec<_> = was.waypoints.iter().map(|w| Waypoint::new(w.x() + by, w.y())).collect();
            road.push(road[0]);
            road
        };
        let reply = |rt: &mut Runtime<State>| {
            press(rt, "Align");
            assert!(says(rt, "Looking for the road on OpenStreetMap…") && !says(rt, "Name"));
            let found = was.aligned(&[road(4e-5)]).ok_or(Unaligned::NoRoad);
            rt.update(|s, _| aligned(s, found));
            frames(rt);
        };
        reply(&mut rt);
        assert!(says(&rt, "Roads © OpenStreetMap contributors") && rt.state.editor.draft == was);
        press(&mut rt, "Cancel");
        assert!(rt.state.editor.draft == was && says(&rt, "Name"));
        reply(&mut rt);
        press(&mut rt, "Keep");
        let d = &rt.state.editor.draft;
        assert!(d.waypoints != was.waypoints && d.sectors.len() == was.sectors.len() && rt.state.editor.built.is_ok());
        press(&mut rt, "Undo");
        assert!(rt.state.editor.draft == was);
        press(&mut rt, "Align");
        rt.update(|s, _| aligned(s, Err(Unaligned::NoRoad)));
        frames(&mut rt);
        press(&mut rt, "Try again");
        assert!(matches!(rt.state.editor.tool, Some(Tool::Finding(_))));
    }

    #[test]
    fn leaving_drops_what_isnt_saved() {
        let mut rt = opened(0);
        let was = rt.state.editor.draft.clone();
        press(&mut rt, "Gate");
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
        press(&mut rt, "Gate");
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
