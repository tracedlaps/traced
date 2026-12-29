# Core notes

These win over `00-shared.md` and `scaffold.md` where they differ. `recorder.recording`, `.replaying` and `.track` are no
longer fields: see below.

## Not verified

- Nothing ran on a device or emulator; the code only compile-checks for Android, against the scaffold's stubs, not the Android agent's code.
  So untried: refusals and dialogs on the real permission flow, `on_focus` -> `State::resume` on return from Settings, the
  recording outliving a destroyed activity (shown only by building a second `State` in a test), Back, text selection
  handles inside a swipeable screen.
- The update check never ran against the real GitHub and changelog; only its parsing is tested, on a made-up reply.
- The swipe's feel and the glide's smoothness were measured from element positions, not watched.

## Recording (`recorder.rs`)

```rust
// impl State: each also moves the screen, and returns at once
fn start(&mut self, track: Option<Arc<Track>>);     // then Route::Live, or the guide, or recorder.refused
fn stop(&mut self);                                 // then Route::Results, or a replay's SavedResults(id)
fn replay(&mut self, id: Uuid, track: Option<Arc<Track>>, timed: Option<(DateTime<Utc>, DateTime<Utc>)>); // then Live
fn start_capture(&mut self);                        // after push(Route::RecordTrack), never before
fn end_capture(&mut self, done: impl FnOnce(&mut State, Vec<Waypoint>) + Send + 'static);
fn request_location(&mut self, done: impl FnOnce(&mut State) + Send + 'static);
fn request_notifications(&mut self, done: impl FnOnce(&mut State) + Send + 'static);

// impl Recorder
fn busy(&self) -> bool;                 // disable Start and Replay
fn recording(&self) -> bool;            // a drive, not a replay or capture
fn replaying(&self) -> Option<Uuid>;    // disable its Delete and its track's choice
fn locate(&self) -> impl Future<Output = Option<Waypoint>> + Send + use<>;  // for bg::run
fn guide_on_start(&mut self) -> bool;   // `start` calls it; the welcome's last page must too
fn guide_done(&mut self) -> bool;       // false: still not allowed
fn skip_guide(&mut self);
fn needs_notifications(&self) -> bool;
fn open_settings(&self);
pub fn refusal(e: &GpsError) -> String; // for the user

pub struct Recorder {
    pub run: Option<Run>, pub starting: bool, pub refused: Option<GpsError>,
    pub last_summary: Option<Arc<RecordingSummary>>,    // None on Route::Results: still finishing
    pub permission: Option<Permission>, pub guide: Option<Guide>,
    pub use_mock: bool, pub force_location_manager: bool,   // the developer switches: just set them
    pub live: Handles,
    ..
}
pub struct Run {    // the view is rebuilt when its shape changes, not with each fix
    pub kind: Kind,                     // Recording | Replay(Uuid, Arc<[GPSFix]>) | Capture
    pub track: Option<Arc<Track>>, pub clock: Clock,    // clock.speed(), clock.set_speed(5.0) for a replay
    pub fix: Option<GPSFix>, pub speed: SpeedometerSnapshot, pub session: Option<LiveSessionSnapshot>,
    pub g: Option<GForceSnapshot>, pub trace: Arc<[Waypoint]>, pub ended: bool, ..
}
pub struct Handles {    // bind them; they move without a rebuild
    pub status, speed, top, average, distance, lap, sector, delta: LiveText,
    pub dot: Dot, pub dial: Dial,       // Dial { ball: Live<[f32; 2]>, sides: [LiveText; 4], peaks, peaks_rev }
}
```

- `run.speed`, `run.g`, `session.delta` and the anchors are only as fresh as the last rebuild: show them through `Handles`.
  From `Run`, take what decides the layout: `session.status`, `laps`, last lap and sector, `best`, the sign of `delta`,
  `g.map(|g| g.aligned)`, `ended`, `fix.is_some()`. No fix rebuilds the view by itself: a
  capture's comes when its `trace` has a second point, so Stop can be enabled. Its map and distance move through `Map` and `Handles`.
- `refused` clears on entering any screen. A refused start leaves the screen where it is.
- A capture lasts as long as its route: leaving it drops it, also while it's still starting.
- `stop` takes every `Route::Live` out of the way back. A recording is saved on `bg`; `recordings` is read again when it's in.
- What runs is in a `thread_local` of the UI thread, not in `State`: a new `State` starts on it, at Live. That holds as long as
  Android keeps calling Rune on its main thread. `Storage::open` opens the store once per process, or a second `State` would
  `recover` (mark as interrupted) the recording still running.
- Scenes: `s.recorder.run = Some(Run { fix, g, .., ..Run::still(Kind::Recording, Some(track)) })` can't be written outside
  `recorder.rs` (a private field): build with `Run::still`, then set fields, as `live::timed` does. `poll` fills the handles.
- The welcome's g-dial: `Dial::default()` kept in its `Ui`, then `dial.show(GForceSnapshot { .. })`.
- For the Android agent: `DeviceGps`, `DeviceImu` and `Background` must be `Send + Sync`. They're made once per process, on the UI
  thread. `request_*` and `location_enabled` are called on a blocking thread; `permission`, `check` and `open_app_settings` on the UI
  thread, so they must return at once. `set_recording` is called from either: on from `bg`, off from wherever the run ends (`live.md`).
- **Open, in Kotlin**: leaving the capture's screen while it's starting switches the service on and off within a frame. As far as
  I know Android, not looked up nor tried: `stopService` before the service has called `startForeground` crashes the app, and `setRecording`'s `addFlags`,
  posted from `bg`, may run after its `clearFlags`, keeping the screen on. `RecordingService` should stop itself once in the foreground if
  it's no longer wanted, and the flag be set from the latest value.

## Tracks (`track_view.rs`)

```rust
pub fn track_view(p: &'static Palette, track: &Arc<Track>, current: Option<usize>,
                  over: impl Fn(Shape, Fit) -> Shape + 'static) -> El;  // whole; as tall as its width asks, unless sized
pub fn thumb(p: &'static Palette, track: &Arc<Track>) -> El;            // 64x48
pub fn live_track(p, cx, recorder: &Recorder, view: MapView) -> Option<El>;  // fills its parent; None without a track
impl Fit { pub fn at(&self, p: SvgPoint) -> [f32; 2]; pub scale: f32 }  // points from metres
```

Draw on top with `|shape, fit| shape.stroke(points.iter().map(|&p| fit.at(p)).collect::<Vec<_>>(), 4.0, color)`, the points from
`layout::svg_point(&track, waypoint)`; pass `|shape, _| shape` for nothing. It runs on each repaint: work the points out before it.
Lines are cached per `Arc<Track>`, so keep the `Arc`s of `saved_tracks` rather than building tracks in a view.

## Swipes, back and the shell

- Only the five tabs' own screens swipe. A child with its own `on_drag` keeps its drags, so maps opt out by themselves. The lap
  chart: `.on_drag(..).touch_drag_axis(true)`, so that up and down still scrolls the page. Anything else: `.own_swipes()`
  (`widgets::OwnSwipes`); `widgets::input` has it, a bare `text_input` doesn't. A sideways scroller keeps its own, by Rune's docs.
- Back is `State::back`. To leave a screen use it, or `replace`; `push` adds to the way back.
- Everything inside the shell changes at once, as in the old app (`instant_changes`): put `.animated_changes()` on what should
  move by itself. `Live` values glide regardless.
- The screen is keyed, so the bar appearing above it doesn't reset its focus or scroll.
- Tab labels stop growing at a text size of 1.3 (`theme::tab_label`): five Portuguese ones don't fit 360 points beyond it.
- Enlarged, on a small screen: Start and why it was refused stay put, and the rest of Speed and Tracks scrolls. The track list has a
  scroll of its own only from 32 text sizes of height: over a scroll inside another, a finger moves the inner one only, even at its end.
- `State::resume` drops a refusal for the permission once that's granted, and starts the capture again if its screen is open.
- The tab bar gives way to the keyboard. The shell pads the insets: screens don't.
- Updates are checked on launch and when the language shown changes; `State::check_updates` checks again.
  `releases == None` is checking.
- `units::lap_time(secs)`, `units::delta(TimeDelta)` (signed) are the old app's formats.
- `Units::track(&track)` is "856 m · 3 sectors", its timed length. In tests: `test::says(&rt, part_of_a_text)`, `test::drag(&mut rt, from, by)`.

## Colours

`theme::ACCENT` is the one line for the accent, share card included. A test fails if a colour is written twice in `theme.rs`.
The launcher icon (`assets/icon.svg`, Android's icon layers) has its own copies.

## Rune gotchas

- `scroll_x` lays its content out unwrapped. `.w_fit().min_w_frac(1.0)` on the content wraps it first, and scrolls only what's still too wide.
- `justify_center` in a scroll cuts the top off once it overflows, out of reach: centre in a `.grow(1.0)` column inside it.
- `Tx::live_only` handlers still commit in debug builds, as a self-check: `rt.check_live_only(false)` in a test counting `stats.commits`.
- `elements()` gives `rect` with live offsets and `target` without.
- Closures in `press_if` need the type: `|s: &mut State| ..`.
- A pager with `claims_drag_axis` takes sideways drags from text fields on touch, though not with a mouse.
- `Live::snap` then `set` in one frame keeps only the last: to come in from somewhere, bind a `Tween::linear`.
- `rune::Gradient` is the element's; a canvas takes `rune::ShapeGradient`.
- In zsh, `ls` is an alias that can hang when piped in a background job; use `/usr/bin/ls`.

## The lag on Tracks

Rune draws an opaque stroke segment by segment, but works a translucent one out as triangles, on the UI thread, from every
point each time it's painted. Sectors are translucent, and a swipe fades everything. So `Drawing` keeps lines no finer than
they're seen (0.1 m, thumbnails 0.1 pt), and a thumbnail is an `El::cache`.

`cargo test --release -p app frames -- --ignored --nocapture`, on the desktop: 12 tracks of up to 5,000 points, 60
recordings. The worst frame, and how many took over 1 ms:

| | before | after |
|---|---|---|
| tap on Tracks | 1,016 ms the first time, 973 again | 10 ms, 7 |
| tap from Tracks to Speed | 973 ms | 4 ms |
| a new track saved: Tracks shown | 1,012 ms | under 2 ms |
| swipe to Tracks | 1,047 ms | 5 ms (1 frame) |
| swipe from Tracks to History | 973 ms | 1 ms (1 frame) |
| Live, following (median) | 66 ms | 0.4 ms |
| Live, whole track (median) | 1.5 ms | 0.3 ms |
| a report | 154 ms | 7 ms |
| Share | 4 ms | 3 ms |
| instances on Tracks | 73,141 | 418 |

`Drawing`s are worked out off the UI thread, at launch and with a save (`Drawing::prepare`): every track is a new `Arc`
after one. Pressing Save still takes 60 ms, as anything on the editor does with a draft of 5,000 points: that's the map.

Simplifying alone left 11 to 22 frames of 2 to 4 ms in each swipe; the cache takes them away. With 40 tracks only the view
grew, from 0.7 ms to 1.8: the cards out of sight aren't painted, so they aren't virtual.

`Layout::view_box` fits the waypoints, not the curve between them, which was cut off on Live with few waypoints: `Drawing`
sets it from the curve. The Dioxus app has the same `Layout`, and so likely the same cut.

## Parity rows

| Row | State | What's left |
|---|---|---|
| A1 | partial | gated and tested; the welcome itself is a stub (08) |
| A2 | done | |
| A3 | partial | tested by touch, on a phone not tried; the lap chart (07) must opt out as above |
| A4 | partial | back from every route tested; Android's own not tried |
| A5 | done | |
| A6 | done | |
| A7 | done | `guide`, `guide-killed` scenes |
| A8 | partial | taken on start and on focus; importing (06) and Android's side not tried |
| A9 | partial | insets and keyboard tested headless; not tried on a device |
| A10 | partial | theme and preferences aside, only a second `State` over a running recording is tested; the screen's input would be lost with its `State` |
| A11 | partial | language, text size and insets followed live, tested; the picker is 08's |
| A12 | done | `lap_time` and `delta` added to `units.rs` |
| A13 | partial | as the scaffold left it; the store now opens once per process |
| R1 | partial | permission, refusals and `refusal()` tested on a fake phone; the panel in `live.md`; no real dialog tried |
| R2 | partial | timed and speed-only drives saved, tested; samples journalled but not checked |
| R3 | partial | asked for at start and stop; the service is Android's |
| R4 | done | Start is disabled while anything runs, tested |
| R5 | done | tested to the store; the finishing text is 07's |
| R6 | partial | wired, not tested |
| R7 | done | tested to its end, trimmed, sped up by touch, and without a track; the button that starts it is 07's |
| R8 | partial | tested on a fake phone, and `killed` not even there; `check()` is Android's |
| R9 | partial | status text ported; the fallback is Android's |
| R10 | partial | the default off Android, `use_mock` on it; the switches are 08's |
| T1 | partial | one line in `theme.rs`; the map and Android's launch window must read it |
| T2 | done | thumbnails added |
| T3 | partial | every core and live state has a scene |
