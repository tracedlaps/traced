//! The slippy map behind the editor, a recorded path, a recording's and a replay's.
//! A stub with the real contract: the Map agent draws it.

use std::sync::Arc;

use rune::{El, el};
use traced_core::track::{Track, Waypoint};

use crate::state::State;

/// Camera, layer, search and gestures, kept by the screen showing the map.
#[derive(Default)]
pub struct Map {}

/// What the map shows, as `packages/ui/src/map.rs`'s `View`.
#[derive(Clone, Default)]
pub struct View {
    pub points: Vec<Waypoint>,
    /// One per point, as `Draft::class`.
    pub classes: Vec<String>,
    pub closed: bool,
    /// Handles between waypoints, dragged to insert one.
    pub midpoints: bool,
    /// Drawn over the imagery: sectors, gates and arrows.
    pub overlay: Option<Arc<Track>>,
    /// A path being traced, drawn as a line.
    pub trace: Vec<Waypoint>,
    /// When replaying `trace`: how many of its points are behind; the rest is drawn faint.
    pub passed: Option<usize>,
    /// Where the phone is; the map follows it until panned.
    pub me: Option<Waypoint>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MapEvent {
    TapMap(Waypoint),
    TapMarker(usize),
    Drag(usize, Waypoint),
    Insert(usize, Waypoint),
}

#[derive(Clone, Copy)]
pub struct Options {
    /// The "My location" button.
    pub locate: bool,
    /// The place search box.
    pub search: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { locate: true, search: true }
    }
}

/// The map filling its parent; `get` finds `m` again in handlers, `on` hears what's done on it.
pub fn map(_m: &Map, _v: &View, _o: Options, _get: fn(&mut State) -> &mut Map, _on: fn(&mut State, MapEvent)) -> El {
    el().grow(1.0).min_h(0.0).role("img").label("map")
}

/// The name of the street at `point`, to call a recorded track.
pub async fn street_at(_point: Waypoint) -> Option<String> {
    None
}
