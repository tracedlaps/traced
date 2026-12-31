//! The slippy map behind the editor, a recorded path, a recording's and a replay's: tiles, a track and its
//! waypoints, a driven path, place search and gestures.
//!
//! The view is laid out for a camera `base` with a margin around it; panning, zooming and gliding only move that
//! through `Live` values, until the margin or the tiles' sharpness runs out and it's laid out again.

mod camera;
mod overlay;
mod roads;
mod search;
#[cfg(test)]
mod tests;
pub mod tiles;

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    sync::Arc,
};

use rune::{
    Drag, El, EnterKeyHint, Live, LiveRev, Phase, ScreenScale, ScrollSpec, TextEdit, Tx, canvas, canvas_with_live, col, el, row, text,
};
use traced_core::track::{Track, Waypoint};

use self::{
    camera::{Camera, MAX_ZOOM, World, bounds, lerp, waypoint, world},
    overlay::{Drive, Overlay},
    search::{Place, places},
    tiles::{Layer, Tiles},
};
pub use self::{roads::roads, search::street_at};
use crate::{
    bg,
    state::State,
    theme::{self, CLEAR, ICON, Palette, RADIUS, SIDE, SMALL_GAP, TOUCH},
    widgets::{self, icons},
};

/// Travel before a press is a drag.
const SLOP: f32 = 6.0;
/// The squares plain waypoints share a handle in.
const APART: f64 = 6.0;
/// How fast a flung map slows down, per second.
const FRICTION: f32 = 4.0;
/// Seconds before asking again for tiles that failed.
const RETRY: f64 = 5.0;
/// The zoom that shows where someone is.
const CLOSE: f64 = 17.0;

/// Camera, layer, search and gestures, kept by the screen showing the map.
#[derive(Default)]
pub struct Map {
    cam: Camera,
    /// What the view is laid out for; `live` takes it to `cam`.
    base: Camera,
    live: Moving,
    layer: Layer,
    tiles: Tiles,
    retry: Option<f64>,
    /// The clock at the last frame.
    now: f64,
    /// The camera when the finger landed, and whether that stopped a fling.
    pressed: (Camera, bool),
    /// Points per second.
    fling: [f32; 2],
    /// Where in the path the line under a finger starts, or the one just lifted from.
    stroke: Option<usize>,
    /// The handle under a finger, and where it was.
    held: Option<(Handle, World)>,
    overlay: RefCell<Option<Rc<Overlay>>>,
    drive: Rc<RefCell<Drive>>,
    drive_rev: LiveRev,
    /// The dot's next position, until the next frame.
    next: Option<Next>,
    glide: Option<Glide>,
    /// Kept in view with the dot until the user does something.
    toward: Option<World>,
    /// When the dot last got a position.
    fixed: f64,
    /// Whether the user panned away from the dot.
    panned: bool,
    /// Whether the user did anything on it.
    touched: bool,
    /// How far what's at the top and at the bottom reaches in.
    reach: [f32; 2],
    /// How clear of the edges to fit what's drawn.
    inset: [f32; 4],
    query: TextEdit,
    places: Vec<Place>,
    note: Option<Note>,
    /// The latest request: a reply to an earlier one, or for a map since left, matches nothing.
    wanted: Arc<()>,
}

/// What's said under the search box, or in its place. Its words are the language's, whichever it is by then.
#[derive(Clone, Debug, PartialEq)]
enum Note {
    Finding,
    Lost,
    NoPlaces,
    Failed(String),
}

impl Note {
    fn text(&self) -> String {
        match self {
            Self::Finding => t!("finding-location"),
            Self::Lost => t!("location-not-found"),
            Self::NoPlaces => t!("no-places"),
            Self::Failed(e) => t!("search-failed", error: e),
        }
    }
}

/// What moves without rebuilding the view, in points of `Map::base`.
struct Moving {
    offset: Live<[f32; 2]>,
    scale: Live<f32>,
    dot: Live<[f32; 2]>,
    /// How far the handle under a finger was dragged.
    dragged: Live<[f32; 2]>,
}

impl Default for Moving {
    fn default() -> Self {
        let still = || Live::new([0.0; 2]);
        Self { offset: still(), scale: Live::new(1.0), dot: still(), dragged: still() }
    }
}

/// Waypoint `.0`, or (`.1`) the middle of the segment after it.
type Handle = (usize, bool);

#[derive(Clone, Copy)]
enum Next {
    Nowhere,
    At(World),
    Behind(usize),
}

/// The dot moves to each position over the time since the last one, so it moves steadily whatever the rate.
struct Glide {
    from: World,
    to: World,
    behind: Option<[f64; 2]>,
    start: f64,
    took: f64,
}

/// What the map shows of a track, as `packages/ui/src/map.rs`'s `View`; what moves is set on the `Map`.
#[derive(Clone, Default)]
pub struct View {
    pub points: Vec<Waypoint>,
    /// One per point, as `Draft::class`.
    pub classes: Vec<String>,
    pub closed: bool,
    /// Handles between waypoints, dragged to insert one.
    pub midpoints: bool,
    /// Points only to look at.
    pub inert: bool,
    /// Drawn over the imagery: sectors, gates and arrows.
    pub overlay: Option<Arc<Track>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapEvent {
    TapMap(Waypoint),
    TapMarker(usize),
    Drag(usize, Waypoint),
    /// A waypoint inserted after the one at the index.
    Insert(usize, Waypoint),
    /// A line is being drawn, or was left: `Map::stroke`.
    Drawing,
    /// It's done.
    Drawn,
}

#[derive(Clone, Copy)]
pub struct Options {
    /// Opens on the location when there's nothing to fit. Its button always shows.
    pub locate: bool,
    /// The place search box.
    pub search: bool,
    /// One finger draws a line; two still move the map.
    pub draw: bool,
    /// Its buttons above each other wherever they fit, as on a phone on its side.
    pub column: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { locate: true, search: true, draw: false, column: false }
    }
}

/// Finds the map again in handlers.
pub type Get = fn(&mut State) -> &mut Map;

thread_local!(static SHOWN: Cell<Option<Get>> = const { Cell::new(None) });

/// Moves the map on screen on; whether the view must be rebuilt. Called by the app's `poll`, before each frame.
pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    // Rebuilding shows it again, if it's still on screen.
    let shown = SHOWN.take();
    let rebuild = shown.is_some_and(|get| get(s).tick(now, tx));
    if !rebuild {
        SHOWN.set(shown);
    }
    rebuild
}

impl Map {
    /// Draws `path`, e.g. a recording's, and fits it.
    pub fn trace(&mut self, path: impl IntoIterator<Item = Waypoint>) {
        self.drive.take();
        self.draw(path);
        self.fit(None);
    }

    /// Draws `path` as far as it's driven, wherever the map is.
    pub fn draw(&mut self, path: impl IntoIterator<Item = Waypoint>) {
        let mut drive = self.drive.borrow_mut();
        (drive.path, drive.dotted, self.stroke) = (path.into_iter().map(world).collect(), false, None);
        drop(drive);
        self.drive_rev.bump();
    }

    /// `path` dotted, to compare with.
    pub fn dot(&mut self, path: impl IntoIterator<Item = Waypoint>) {
        self.draw(path);
        self.drive.borrow_mut().dotted = true;
    }

    /// The line being drawn, or just drawn.
    pub fn stroke(&self) -> Vec<Waypoint> {
        self.stroke.map_or_else(Vec::new, |from| self.drive.borrow().path[from..].iter().copied().map(waypoint).collect())
    }

    /// Metres to a point and a half of the screen: as near as a finger is told apart.
    pub fn precision(&self) -> f64 {
        let y = waypoint(self.cam.center).y().to_radians();
        1.5 * 40_075_017.0 * y.cos() / (256.0 * self.cam.zoom.exp2())
    }

    /// Whether its buttons are above each other, else along the bottom, where there's room for icons only.
    pub fn tall(&self) -> bool {
        self.cam.size[1] >= TALL
    }

    fn column(&self, o: Options) -> bool {
        self.tall() || o.column && self.cam.size[1] >= COLUMN
    }

    /// Whether there's room for buttons at the bottom.
    pub fn roomy(&self) -> bool {
        self.reach[0] + self.reach[1] <= self.cam.size[1]
    }

    /// Glides the dot to `me`, and the map with it until panned.
    pub fn follow(&mut self, me: Option<Waypoint>) {
        self.next = Some(me.map_or(Next::Nowhere, |p| Next::At(world(p))));
    }

    /// Follows `me` with `line` in view too, closing in on them as they near.
    pub fn approach(&mut self, me: Option<Waypoint>, line: Waypoint) {
        self.toward = Some(world(line));
        self.follow(me);
    }

    /// Glides the dot along the path until `passed` of its points are behind, the rest drawn faint.
    pub fn replay(&mut self, passed: usize) {
        self.next = Some(Next::Behind(passed));
    }

    /// Shows all of `around`, else of the path; whether there was either.
    fn fit(&mut self, around: Option<[World; 2]>) -> bool {
        let around = around.or_else(|| bounds(self.drive.borrow().path.iter().copied()));
        if let Some(around) = around
            && self.cam.size[0] > 0.0
        {
            self.stop();
            self.cam.fit(around, self.inset);
            self.place();
        }
        around.is_some()
    }

    fn fly(&mut self, to: Waypoint) {
        self.stop();
        self.panned = false;
        (self.cam.center, self.cam.zoom) = (world(to), CLOSE);
        self.place();
    }

    /// Ends a fling; whether there was one.
    fn stop(&mut self) -> bool {
        std::mem::take(&mut self.fling) != [0.0; 2]
    }

    /// Moves what's drawn to where the camera is; whether that takes laying it out again.
    fn place(&mut self) -> bool {
        let far = !self.base.covers(&self.cam);
        if far {
            self.lay_out();
        }
        let (offset, scale) = self.base.onto(&self.cam);
        self.live.offset.set(offset);
        self.live.scale.set(scale);
        if let Some(dot) = self.drive.borrow().dot {
            self.live.dot.set(self.base.screen(dot));
        }
        far
    }

    fn lay_out(&mut self) {
        self.base = self.cam;
        // A few coarse tiles show until the sharp ones arrive.
        let z = self.layer.level(self.base.zoom);
        let tiles: Vec<_> = [z.saturating_sub(3), z].into_iter().flat_map(|z| self.base.tiles(z)).collect();
        self.tiles.want(self.layer, &tiles);
    }

    /// `place`, from a handler: the view is only rebuilt if needed.
    fn moved(&mut self, tx: &mut Tx) {
        self.touched = true;
        if !self.place() {
            tx.live_only();
        }
        if self.fling != [0.0; 2] {
            tx.wake_at(tx.clock());
        }
    }

    /// Before a frame: the fling, the glide, and tiles to ask for again. Whether the view must be rebuilt.
    fn tick(&mut self, now: f64, tx: &mut Tx) -> bool {
        let dt = (now - std::mem::replace(&mut self.now, now)).clamp(0.0, 0.1) as f32;
        if self.fling != [0.0; 2] {
            self.cam.pan(self.fling.map(|v| v * dt));
            self.fling = self.fling.map(|v| v * (-FRICTION * dt).exp());
            if self.fling[0].hypot(self.fling[1]) < 10.0 {
                self.stop();
            }
        }
        let appeared = self.next.take().is_some_and(|next| self.aim(next, now));
        self.glide(now);
        let mut rebuild = self.place() || appeared;
        if self.tiles.any_failed() {
            let due = *self.retry.get_or_insert(now + RETRY);
            tx.wake_at(due);
            if now >= due {
                self.retry = None;
                self.tiles.forget_failed();
                self.lay_out();
                self.place();
                rebuild = true;
            }
        }
        if self.fling != [0.0; 2] || self.glide.is_some() {
            tx.wake_at(now);
        }
        rebuild
    }

    /// Starts the dot towards `next`; whether it appeared or went.
    fn aim(&mut self, next: Next, now: f64) -> bool {
        let mut drive = self.drive.borrow_mut();
        let (to, behind) = match next {
            Next::Nowhere => (None, None),
            Next::At(p) => (Some(p), None),
            Next::Behind(n) => {
                let i = n.saturating_sub(1) as f64;
                let from = *drive.behind.get_or_insert(i);
                (drive.at(i).filter(|_| n > 0), Some([from, i]))
            }
        };
        let was = drive.dot;
        let took = (now - std::mem::replace(&mut self.fixed, now)).min(2.0);
        self.glide = to.map(|to| Glide { from: was.unwrap_or(to), to, behind, start: now, took });
        if to.is_none() {
            (drive.dot, drive.behind) = (None, behind.map(|[_, i]| i));
            self.drive_rev.bump();
        } else if was.is_none() && !self.panned && self.cam.zoom < 15.0 {
            self.cam.zoom = CLOSE;
        }
        was.is_some() != to.is_some()
    }

    fn glide(&mut self, now: f64) {
        let Some(g) = &self.glide else { return };
        let t = ((now - g.start) / g.took.max(1e-3)).min(1.0);
        let mut drive = self.drive.borrow_mut();
        drive.behind = g.behind.map(|[a, b]| a + (b - a) * t);
        let dot = drive.behind.and_then(|i| drive.at(i)).unwrap_or(lerp(g.from, g.to, t));
        drive.dot = Some(dot);
        if !self.panned {
            match self.toward.filter(|_| !self.touched).and_then(|line| bounds([dot, line])) {
                Some(both) => {
                    self.cam.fit(both, self.inset);
                    self.cam.zoom = self.cam.zoom.min(CLOSE);
                }
                None => self.cam.center = dot,
            }
        }
        if g.behind.is_some() {
            self.drive_rev.bump();
        }
        if t == 1.0 {
            self.glide = None;
        }
    }

    /// One finger on the map: pans and flings it, or taps.
    fn drag(&mut self, d: &Drag, tx: &mut Tx) -> Option<MapEvent> {
        let travelled = d.dx.hypot(d.dy) > SLOP;
        match d.phase {
            Phase::Down => self.pressed = (self.cam, self.stop()),
            Phase::Move if travelled => {
                self.panned = true;
                self.cam = self.pressed.0;
                self.cam.pan([d.dx, d.dy]);
            }
            Phase::Up if d.cancelled() => {}
            Phase::Up if travelled => self.fling = d.velocity(),
            // Stopping a fling isn't a tap.
            Phase::Up if !self.pressed.1 => return Some(MapEvent::TapMap(waypoint(self.cam.world([d.x, d.y])))),
            _ => {}
        }
        self.moved(tx);
        None
    }

    /// One finger on the map, drawing. A second one landing drops the line: they move the map.
    fn sketch(&mut self, d: &Drag, tx: &mut Tx) -> MapEvent {
        let (at, cam) = ([d.x, d.y], self.cam);
        let mut drive = self.drive.borrow_mut();
        let path = &mut drive.path;
        let done = match d.phase {
            Phase::Down => {
                self.fling = [0.0; 2];
                self.stroke = Some(path.len());
                path.push(cam.world(at));
                false
            }
            Phase::Move => {
                let far = |&last: &World| {
                    let [x, y] = cam.screen(last);
                    (x - at[0]).hypot(y - at[1]) >= 2.0
                };
                if self.stroke.is_some() && path.last().is_none_or(far) {
                    path.push(cam.world(at));
                }
                false
            }
            Phase::Up => {
                let from = self.stroke.unwrap_or(path.len());
                let done = !d.cancelled() && path.len() - from > 1;
                if !done {
                    path.truncate(from);
                    self.stroke = None;
                }
                done
            }
        };
        self.touched = true;
        self.drive_rev.bump();
        if done {
            return MapEvent::Drawn;
        }
        tx.live_only();
        MapEvent::Drawing
    }

    /// One finger on the target around `at`: drags or taps the nearest of the handles `shown`, as targets overlap. What it did,
    /// once lifted.
    fn drag_handle(&mut self, at: World, shown: &[(Handle, World)], d: &Drag, tx: &mut Tx) -> Option<MapEvent> {
        let travelled = d.dx.hypot(d.dy) > SLOP;
        match d.phase {
            Phase::Down => {
                self.stop();
                let [x, y] = self.cam.screen(at);
                let finger = [x + d.x - d.w / 2.0, y + d.y - d.h / 2.0];
                let off = |&(_, w): &(Handle, World)| {
                    let [x, y] = self.cam.screen(w);
                    (x - finger[0]).hypot(y - finger[1])
                };
                self.held = shown.iter().min_by(|a, b| off(a).total_cmp(&off(b))).copied();
            }
            Phase::Move => {
                if travelled {
                    self.live.dragged.set([d.dx, d.dy].map(|v| v / self.live.scale.get()));
                }
                tx.live_only();
            }
            Phase::Up => {
                let ((i, middle), from) = self.held.take()?;
                self.live.dragged.set([0.0; 2]);
                let [x, y] = self.cam.screen(from);
                let to = waypoint(if travelled { self.cam.world([x + d.dx, y + d.dy]) } else { from });
                return match middle {
                    _ if d.cancelled() => None,
                    true => Some(MapEvent::Insert(i, to)),
                    false if travelled => Some(MapEvent::Drag(i, to)),
                    false => Some(MapEvent::TapMarker(i)),
                };
            }
        }
        None
    }

    fn found(&mut self, reply: Result<Vec<Place>, String>) {
        (self.places, self.note) = match reply {
            Ok(places) if places.is_empty() => (places, Some(Note::NoPlaces)),
            Ok(places) => (places, None),
            Err(e) => (Vec::new(), Some(Note::Failed(e))),
        };
    }

    /// Where a map with nothing to fit opens, unless it's in use by now.
    fn opened(&mut self, here: Option<Waypoint>) {
        match self.touched {
            true => self.note = None,
            false => self.located(here),
        }
    }

    fn located(&mut self, here: Option<Waypoint>) {
        self.note = here.is_none().then_some(Note::Lost);
        if let Some(here) = here {
            self.fly(here);
        }
    }

    fn overlay(&self, track: &Arc<Track>) -> Rc<Overlay> {
        let mut drawn = self.overlay.borrow_mut();
        match &*drawn {
            Some(o) if Arc::ptr_eq(&o.track, track) => o.clone(),
            _ => drawn.insert(Rc::new(Overlay::new(track))).clone(),
        }
    }
}

/// The map filling its parent; `get` finds `m` again in handlers, `on` hears what's done on it.
pub fn map(p: &'static Palette, m: &Map, v: &View, o: Options, get: Get, on: fn(&mut State, MapEvent)) -> El {
    SHOWN.set(Some(get));
    let around = bounds(v.points.iter().map(|&w| world(w))).or_else(|| bounds(m.overlay(v.overlay.as_ref()?).outline.iter().copied()));
    let view = el()
        .key("map")
        .role("application")
        .label(t!("map"))
        .grow(1.0)
        .min_h(0.0)
        .fill(p.line)
        .clip_rounded(0.0)
        .on_layout_tx(move |s: &mut State, [_, _, w, h], _| {
            let m = get(s);
            let opened = m.cam.size == [0.0; 2];
            m.cam.size = [w, h];
            // Of what floats over it.
            m.inset = match () {
                _ if o.search => [24.0, 76.0, 84.0, 84.0],
                _ if h >= TALL => [24.0, 24.0, 84.0, 84.0],
                _ if m.column(o) => [24.0, 24.0, 84.0, 24.0],
                _ => [48.0; 4],
            };
            m.place();
            if opened && !m.fit(around) && o.locate {
                find_me(s, get, Map::opened);
            }
        })
        .touch_drags_at_once()
        .on_drag(move |s: &mut State, d, tx| {
            let m = get(s);
            if let Some(event) = if o.draw { Some(m.sketch(d, tx)) } else { m.drag(d, tx) } {
                on(s, event);
            }
        })
        .on_wheel(move |s: &mut State, e, tx| {
            let m = get(s);
            // Two fingers pan; a mouse wheel zooms.
            if e.touch || e.precise {
                m.cam.pan([e.dx, e.dy])
            } else {
                m.cam.zoom_at((e.dy / 200.0).exp2(), [e.x, e.y])
            }
            m.moved(tx);
            true
        })
        .on_magnify(move |s: &mut State, e, tx| {
            let m = get(s);
            m.cam.zoom_at(1.0 + e.delta, [e.x, e.y]);
            m.moved(tx);
            true
        });
    if m.cam.size == [0.0; 2] {
        return view;
    }
    view.child(world_view(p, m, v, get, on)).child(search_box(p, m, o.search, get)).child(buttons(p, m, o, around, get)).child(
        text(m.layer.attribution())
            .font(theme::tab())
            .color(p.map.attribution_fg)
            .px(5.0)
            .fill(p.map.attribution_bg)
            .pin(Some(0.0), None, None, Some(0.0))
            .inert(),
    )
}

/// What moves with the map, laid out for `m.base`.
fn world_view(p: &'static Palette, m: &Map, v: &View, get: Get, on: fn(&mut State, MapEvent)) -> El {
    let base = m.base;
    let [w, h] = base.size;
    let sharpest = m.layer.level(base.zoom);
    let tiles = (sharpest.saturating_sub(5)..=sharpest).flat_map(|z| {
        let n = f64::from(z).exp2();
        base.tiles(z).into_iter().filter_map(move |t| {
            let corner = |x: u32, y: u32| base.screen([f64::from(x) / n, f64::from(y) / n]);
            let ([x0, y0], [x1, y1]) = (corner(t.1, t.2), corner(t.1 + 1, t.2 + 1));
            // Half a point over, so neighbours show no seam.
            let tile = || el().absolute(x0, y0).size(x1 - x0 + 0.5, y1 - y0 + 0.5);
            m.tiles.get(m.layer, t).map(|image| tile().key(format!("{:?}{t:?}", m.layer)).pixels(image.pixels()))
        })
    });
    let over = |shape: El, key: &'static str| shape.key(key).absolute(0.0, 0.0).size(w, h).inert().a11y_hidden();
    let track = v.overlay.as_ref().map(|t| over(canvas(m.overlay(t).shape(p, &base)), "track"));
    let drive = m.drive.clone();
    let path = canvas_with_live(&m.drive_rev, move |_, _, shape| drive.borrow().shape(p, &base, shape));
    let me = el().size(16.0, 16.0).radius(8.0).fill(p.accent).border(3.0, p.map.light).outline(6.0, 0.0, p.map.halo);
    let me = me.key("me").absolute(-8.0, -8.0).live_offset(&m.live.dot).screen_box(true).inert().a11y_hidden();
    el().key("world")
        .absolute(0.0, 0.0)
        .size(w, h)
        .origin(0.0, 0.0)
        .live_offset(&m.live.offset)
        .live_scale_screen(&m.live.scale, ScreenScale::STROKES)
        .instant_changes()
        .children(tiles)
        .children(track)
        .child(over(path, "path"))
        .children(handles(p, m, v, get, on))
        .children(m.drive.borrow().dot.map(|_| me))
}

/// The waypoints and, between those far enough apart, the handles to insert one. Of plain waypoints within `APART`, one shows
/// for all until zoomed in; at the closest, each does.
fn handles(p: &'static Palette, m: &Map, v: &View, get: Get, on: fn(&mut State, MapEvent)) -> Vec<El> {
    let at: Vec<_> = v.points.iter().map(|&w| world(w)).collect();
    let n = at.len();
    let segments = if !v.midpoints {
        0
    } else if v.closed && n > 2 {
        n
    } else {
        n.saturating_sub(1)
    };
    let middles = (0..segments).filter_map(|i| {
        let (a, b) = (at[i], at[(i + 1) % n]);
        let (middle, [p0, p1]) = (lerp(a, b, 0.5), [a, b].map(|w| m.base.screen(w)));
        ((p0[0] - p1[0]).hypot(p0[1] - p1[1]) >= 64.0 && m.base.near(m.base.screen(middle))).then_some(((i, true), middle))
    });
    let (all, mut taken) = (m.base.zoom >= MAX_ZOOM - 0.5, HashSet::new());
    let points = at.iter().enumerate().map(|(i, &w)| ((i, false), w)).filter(|&(handle, w)| {
        m.base.near(m.base.screen(w)) && (all || v.classes[handle.0] != "waypoint" || taken.insert(m.base.cell(w, APART)))
    });
    let shown: Rc<[_]> = middles.chain(points).collect();
    let el_of = |&(handle, from): &(Handle, World)| {
        let ([x, y], (i, middle), near) = (m.base.screen(from), handle, shown.clone());
        if v.inert {
            let dot = el().size(13.0, 13.0).radius(6.5).fill(p.map.light).border(2.5, p.map.dark).screen_box(true);
            return dot.key(format!("dot-{i}")).absolute(x - 6.5, y - 6.5).inert().a11y_hidden();
        }
        let target = el()
            .key(format!("{}-{i}", if middle { "middle" } else { "point" }))
            .absolute(x - TOUCH / 2.0, y - TOUCH / 2.0)
            .size(TOUCH, TOUCH)
            .center()
            .screen_box(true)
            .touch_drags_at_once()
            .on_drag(move |s: &mut State, d, tx| {
                if let Some(event) = get(s).drag_handle(from, &near, d, tx) {
                    on(s, event);
                }
            });
        let target = if m.held.is_some_and(|(held, _)| held == handle) { target.live_offset(&m.live.dragged) } else { target };
        if middle {
            let dot = el().size(12.0, 12.0).radius(6.0).fill(p.map.midpoint).border(2.0, p.map.light).border_dash(3.0, 3.0);
            return target.child(dot).a11y_hidden();
        }
        let class = &v.classes[i];
        let is = |name| class.split(' ').any(|c| c == name);
        let (fill, border, color) = match () {
            _ if is("start") => (p.map.dark, 3.0, p.map.light),
            _ if is("finish") => (p.map.light, 5.0, p.map.dark),
            _ if is("gate") => (p.accent, 3.0, p.map.light),
            _ => (p.map.light, 2.5, p.map.dark),
        };
        let size = if is("selected") { 28.0 } else { 18.0 };
        let dot = el().size(size, size).radius(size / 2.0).fill(fill).border(border, color);
        let dot = if is("selected") { dot.outline(4.0, 0.0, p.accent) } else { dot };
        target.child(dot).role("button").label(t!("waypoint-n", n: i + 1)).checked(is("selected")).paint_order((class != "waypoint").into())
    };
    shown.iter().map(el_of).collect()
}

fn find_me(s: &mut State, get: Get, done: fn(&mut Map, Option<Waypoint>)) {
    let here = s.recorder.locate();
    get(s).note = Some(Note::Finding);
    ask(s, get, here, done);
}

/// Hands `reply` to the map that asked, unless it's gone or asked for something else since.
fn ask<T: Send + 'static>(s: &mut State, get: Get, reply: impl Future<Output = T> + Send + 'static, done: fn(&mut Map, T)) {
    let wanted = Arc::new(());
    get(s).wanted = wanted.clone();
    bg::run(reply, move |s, reply| {
        let m = get(s);
        if Arc::ptr_eq(&m.wanted, &wanted) {
            done(m, reply);
        }
    });
}

/// `e` floating over the map.
pub fn float(p: &Palette, e: El) -> El {
    e.radius(RADIUS).fill(p.bg).shadow(2.0, 8.0, p.shadow)
}

/// Where to `search`, over what it found and the note.
fn search_box(p: &Palette, m: &Map, search: bool, get: Get) -> El {
    let input = widgets::input(p, &m.query, t!("search-place"), |_| unreachable!())
        .on_edit(move |s: &mut State| &mut get(s).query)
        .enter_key_hint(EnterKeyHint::Search)
        .on_submit(move |s: &mut State, tx| {
            let query = get(s).query.text.trim().to_string();
            if !query.is_empty() {
                tx.blur();
                get(s).note = None;
                ask(s, get, places(query), Map::found);
            }
        })
        .grow(1.0)
        .min_w(0.0)
        .border(0.0, CLEAR)
        .padding(12.0);
    let input = float(p, row()).items_center().pl(14.0).shrink_by(0.0).child(widgets::icon(icons::SEARCH, 20.0, p.muted)).child(input);
    let note = m.note.as_ref().map(|n| {
        float(p, col())
            .key("note")
            .px(12.0)
            .py(SMALL_GAP)
            .role("button")
            .label(n.text())
            .child(widgets::body(p, n.text()))
            .on_press(move |s: &mut State| get(s).note = None)
    });
    let places = m.places.iter().enumerate().map(|(i, place)| {
        let at = place.at;
        col()
            .key(format!("place-{i}"))
            .role("button")
            .label(place.name.as_str())
            .px(12.0)
            .py(10.0)
            .child(widgets::body(p, &place.name).font(theme::text_style(14.4, 400.0)))
            .on_press(move |s: &mut State| {
                let m = get(s);
                m.places.clear();
                m.fly(at);
            })
    });
    let rows = places.enumerate().flat_map(|(i, row)| (i > 0).then(|| widgets::rule(p)).into_iter().chain([row]));
    let list = float(p, col()).key("places").min_h(0.0).shrink().scroll(ScrollSpec::default()).clip_rounded(RADIUS).children(rows);
    let list = (!m.places.is_empty()).then_some(list);
    col()
        .gap(4.0)
        .pin(Some(12.0), Some(12.0), Some(12.0), None)
        .max_h(m.cam.size[1] - 36.0)
        .on_layout_tx(move |s: &mut State, [_, _, _, h], _| get(s).reach[0] = if h > 0.0 { h + 12.0 } else { 0.0 })
        .children(search.then_some(input))
        .children(note)
        .children(list)
}

/// A square one over the map; `label` says what it does.
pub fn float_icon(p: &Palette, d: &str, label: String) -> El {
    float(p, el()).center().size(SIDE, SIDE).role("button").label(label).press_scale(0.95).child(widgets::icon(d, ICON, p.fg))
}

/// The height that has room for all buttons above each other.
const TALL: f32 = 300.0;
/// How high they are then.
const COLUMN: f32 = 3.0 * SIDE + 2.0 * SMALL_GAP;

/// Down the right side, or along the bottom of a map too low for that.
fn buttons(p: &Palette, m: &Map, o: Options, around: Option<[World; 2]>, get: Get) -> El {
    let layer = match m.layer {
        Layer::Satellite => t!("layer-streets"),
        Layer::Streets => t!("layer-satellite"),
    };
    let fit = around.is_some() || !m.drive.borrow().path.is_empty();
    let column = m.column(o);
    let (buttons, up) = if column { (col(), ((m.cam.size[1] - COLUMN) / 2.0).min(24.0)) } else { (row(), 24.0) };
    // Where there's no room for both, what's at the top stays.
    let buttons = if m.roomy() { buttons } else { buttons.opacity(0.0).inert() };
    buttons
        .gap(SMALL_GAP)
        .pin(None, None, Some(12.0), Some(up))
        // A search box at the top evens them out.
        .on_layout_tx(move |s: &mut State, [_, _, _, h], _| {
            let m = get(s);
            m.reach[1] = h + up;
            let covered = if o.search || column { 0.0 } else { m.reach[1] };
            if std::mem::replace(&mut m.cam.covered, covered) != covered {
                if !m.panned && m.drive.borrow().dot.is_none() {
                    m.fit(None);
                }
                m.place();
            }
        })
        .child(float_icon(p, icons::LAYERS, layer).on_press(move |s: &mut State| {
            let m = get(s);
            m.layer = m.layer.other();
            m.lay_out();
            m.place();
        }))
        .child(float_icon(p, icons::LOCATE, t!("my-location")).on_press(move |s: &mut State| find_me(s, get, Map::located)))
        .children(fit.then(|| {
            float_icon(p, icons::FIT, t!("fit-track")).on_press(move |s: &mut State| {
                let m = get(s);
                m.touched = true;
                m.fit(around);
            })
        }))
}
