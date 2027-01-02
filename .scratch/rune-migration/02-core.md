# 02 Core: shell and recording

Stage 2, alongside Android (03) and Map (04). Worktree `rune-core`, branch `rune-core`. Parity rows A*, R*, T*.

## Owns

`src/{lib,main,state,bg,theme,scenes,prefs,storage,recorder,update}.rs`, `src/widgets/`, `src/track_view.rs`,
`src/screens/{shell,guide}.rs`.

## Build

- **Shell** (`views/shell.rs`, `views/mod.rs`): tab bar, raised active tab, bars above the screen, swipe between tabs, back
  (Rune delivers Android's back as Escape; unconsumed, the activity goes to the background), insets, the guide. The swipe must
  not fight scrolling, maps, the lap chart or text fields: settle how a child opts out and write it down for the screen agents.
- **Recorder** (`recorder.rs`): everything `RecorderCtx` does, on `platform::{gps, imu, background}` and the mock. Split as in the
  prototype: per-fix values into `Live` handles the screens bind to; changes of shape (status, lap, sector, start, stop) wake a
  rebuild. Publish what the Live screen needs as handles: speed, stats, clocks, delta, g-force, position with a glide time.
  Recording, journalling, stopping and saving run on the `bg` runtime, never on a frame.
- **`update.rs`**: `check`, `install`, `describe`, checked on launch and when the language changes.
- **`track_view.rs`**: a track on a canvas in theme colours: outline, sectors (one highlighted), gates, boundary, arrows, and a
  slot for what a screen draws on top, in the track's coordinates. Thumbnail, whole-track and follow variants (parity L2, L5, H5).
  Geometry from `Layout`; strokes don't scale with the zoom. Cached: not re-derived each frame.
- **System events**: theme, language and font scale followed live; the incoming file on start and on resume; permission re-read on resume
  (Pedro may have changed it in Settings).

## Tests worth having

Start → fixes → laps → stop → saved, on the mock with a temp store and no frames drawn while it runs; replay at 10×; a start
refused for each reason; leaving a screen mid-recording; back from every route; a swipe across each tab, and one that must not
switch; no view rebuild over 100 fixes.

## Done when

The mock drive can be started, watched change (a plain Live stub is fine), stopped and found in the store, from a headless test.
You will then be asked to build the Live screens (05), so keep what you learn in your notes.
