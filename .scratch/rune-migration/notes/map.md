# Map (04)

Branch `rune-map`. All of it is in `packages/app/src/map/`, plus the keys `map` and `waypoint-n` in both `.ftl` files.

## What a host does

```rust
// In lib.rs's `poll`: without it nothing flings, glides, follows or retries.
let moved = map::poll(s, now, tx);          // after `s.recorder.poll`, and on every call: not behind a `||`

pub struct Ui { map: Map, .. }                       // `Map::default()` again each time the screen opens: it fits once
map::map(p, &ui.map, &view, Options::default(), get, on)   // fills its parent; `get: fn(&mut State) -> &mut Map`

View { points, classes, closed, midpoints, overlay } // the draft; changing it needs a rebuild
Options { locate, search }                           // both true; `locate` is only about opening, "My location" always shows
MapEvent::{TapMap(at), TapMarker(i), Drag(i, to), Insert(i, at)}   // a drag is told once, when lifted

// What moves is set on the `Map`, not in `View`:
m.trace(path)        // replaces the path and fits it
m.draw(path)         // the path driven so far, without fitting it
m.follow(Some(p))    // the dot glides there, the map with it until panned; None removes it
m.replay(passed)     // the dot glides along `trace`'s path; the part ahead is faint

map::street_at(p).await -> Option<String>
```

Differs from `00-shared.md`: `map` also takes the palette and the view's `trace`, `passed` and `me` became methods, so a fix needs no new
`View`. `s.recorder.locate()` is "my location".

The map keeps its drags from a parent with `claims_drag_axis(true)` and `touch_drag_axis(true)`, as Core's shell has, and from a scrolling
page: tested in `saved_results.rs` and `shell.rs`. Don't use `on_edge_drag` over it.

Without `search`, "Finding your location…" and "not found" show in the box's place. The old map hid them with the box.

## How it works

- The view is laid out for the camera `base`, 160 pt past each edge. `Map::cam` moves off it through two `Live` values; past the margin or
  half a zoom level it's laid out again (`place`).
- "My location" and searches go through `ask`: a reply counts only for the map that asked, and only if it's its latest request.
- Without a search box the buttons' height is `Camera::covered`: following and fitting use the part above them.
- The location a new track opens on (`Map::opened`) is dropped once the map was touched; "My location" always moves it.
- `Map::reach` is how far the search box, its note and list come down, and the buttons up. Where they'd meet, the buttons are laid out
  but not shown. A list longer than the map scrolls.
- `poll` keeps the shown map in a thread-local that `map()` sets on each build, so a screen that was left stops asking for frames.
- Lines are in world coordinates, worked out once per `Arc<Track>`. `stroke` drops what's out of view or within half a point of straight:
  a 12 000-point path went from about 12 900 drawn pieces to 1 850, everything on the map included.
- Tiles are Rune's `ImageCache` + `PersistentCache` (100 MB, 8192 files, `cache_dir()/tiles`), which honours `Cache-Control` and `ETag`.
  Dropping an `Image` cancels its fetch; the last request is served first; a failed one must be `evict`ed to be asked for again.
- `Image::is_ready()` is also true of a failed image.
- Tests and `--flag` runs draw their tiles (`tiles::drawn`); set `map.tiles.fetch` to fake the network.

## Checks

`cargo test -p app map::`. By hand, `cargo test -p app map::tests::<name> -- --ignored --nocapture`: `snaps` (to
`target/snaps/map-*.png`), `real_services` (Esri, OSM, Nominatim), `frame_times` (add `--profile app-release`).
`snaps` has what the screens' own scenes don't show. The tests drive the editor's map and Live's.

CPU per frame, app-release, on a desktop with other builds running (240 frames each, 12 000-point path). Not measured on a phone.
From before `frame_times` ran in the whole editor, so without its sheet:

| | 40 waypoints, median / 99% / worst ms | 300 waypoints |
|---|---|---|
| fast pan | 0.4 / 3.1 / 3.8 | 1.5 / 7.8 / 11.6 |
| fling | 0.3 / 2.7 / 3.4 | 1.4 / 17.6 / 23.9 |
| zoom | 0.8 / 12.3 / 31.0 | 4.5 / 37.6 / 50.8 |
| drag a waypoint | 0.2 / 0.5 / 1.4 | 1.0 / 4.2 / 7.4 |
| follow | 0.4 / 3.2 / 9.2 | 3.4 / 11.9 / 27.8 |
| replay | 0.6 / 0.9 / 4.8 | 3.2 / 4.6 / 10.5 |

The slow frames are those laying the map out again (a tenth of a fast pan's) and, when zooming, those right after, in the renderer's
encode step: probably tiles reaching the GPU, not confirmed. `Image::warm()` didn't help.

## Parity

| Row | State |
|---|---|
| M1 | done; two-finger pan has no inertia of its own |
| M2 | done, but "my location" was tried only on the scaffold's stub, which finds none, not on Core's `Recorder::locate`; it jumps where Leaflet flew |
| M3 | done |
| M4 | the map's part done (tap, drag, insert, select); Delete point is the editor's |
| M6 | the drawing done; the summary is the editor's |
| M11 | the map's part done; no screen shows it yet |

## Colours

`theme.rs`'s `map.halo` is 40% black where `map.css` has 20% (`#0003`).
