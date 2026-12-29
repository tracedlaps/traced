# Speed, Tracks and Live notes

## Not verified

- Nothing ran on a device or emulator. The bar icons' colour was only shown to be asked for: headless has no bars.
- No snapshot shows real tiles: `--flag` runs draw their own.
- The permission dialog and Open settings were never pressed on a phone; the panel's texts were tested by setting `recorder.permission`.
- The glide's smoothness was measured from element positions, not watched.

## API

```rust
widgets::g_dial(p: &'static Palette, dial: &Dial, aligned: bool) -> El;    // 112 points wide, "calibrating" below until aligned
speed::start_panel(s: &State, p: &Palette, track: Option<Arc<Track>>) -> [El; 2];  // GPS and permission, then Start
live::timed(s: &mut State);                       // scene: in the second sector of a lap
recorder::waypoint(fix: GPSFix) -> Waypoint;      // for `Map::follow` and `Map::draw`
Run::passed(&self) -> Option<usize>;              // a replay's fixes behind, for `Map::replay`
test::saved_drive(s: &mut State, track: &Arc<Track>, secs: i64) -> Uuid;   // tests: a finished recording at 72 km/h
```

`widgets::choices` is now as tall as `.modes .button` (43 points, was 57), in `theme::choice()`. In it and in `widgets::equal_row`, buttons that don't
fit side by side, enlarged, go below; a button's label wraps between its words.

## A map that moves without a rebuild

`lib.rs`'s `poll` reads the run first, then `live::poll` tells the map what's new, then `map::poll` moves it: all in the same frame. The path
itself is set in `live::Ui::new`, so on each entry.

## Layout

- The old app's Live doesn't scroll (`#main` hides what overflows), so enlarged it cuts the panel. Here the map has the height left over,
  down to none. After that the speed, stats and session scroll; the replay's speeds, the GPS status, "GPS
  ended" and Stop don't.
- Clocks and deltas are `text(widest).live_text(..)`: the placeholder sizes the box, so ticking moves nothing (tested by element rects).
- The speedometer ignores the system's text size: enlarged, three digits don't fit beside the dial. When the lap clock and the delta don't
  fit side by side (360 points at 1.5), the delta goes below.
- The follow map's fade is an ellipse touching all four sides of the box: `closest-side` without `circle` is one in CSS. It was a circle.

## Differences from the old app

- Without a track, Stop is at the bottom instead of right below the stats. Without an accelerometer the speed is centred on the whole
  width, where the old grid kept the dial's column empty.
- A replay that ended keeps its last speed and dot instead of dropping to 0.
- As in the old app, a drive without a track shows no map: the only map on Live is a replay's.

## The system's bars

`lib.rs`'s `poll` calls `Tx::set_color_scheme` when `State::theme` isn't what `State::bars` was last told, so `State::choose(theme)` is
enough. A new `State` tells it again. System hands the choice back.

## In the background, without frames

Android draws none, so `poll` and `bg::run`'s `done` wait. Read from the code, not tried:

- Recording, journalling and lap timing go on: none need a frame.
- The service follows a guard, `Awake`, made on `bg` once a recording, capture or replay has started and dropped there once it's saved (a
  capture's path read; a replay's on the press). Guards are counted, so a recording saving while the next starts doesn't switch the next one's
  service off. Tested on the fake phone without frames; a refused or failed start never switches it on.
- `last_summary`, `recordings` and the way to stop wait for the next frame.
- The 10 Hz tick goes on asking for frames during a lap; each is only a wake-up.

## Parity rows

| Row | State | What's left |
|---|---|---|
| L1 | done | |
| L2 | done | |
| L3 | done | |
| L4 | done | |
| L5 | done | not watched on a phone |
| L6 | done | |
| L7 | done | real tiles not seen here |
| L8 | done | |
| L9 | partial | rebuilds counted; 60 fps not measured on this screen |
