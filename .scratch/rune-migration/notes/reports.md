# Reports notes (spec 07)

Files: `screens/{history,saved_results,results,report,lap_chart}.rs`.

## Not verified

- Nothing ran on a device or emulator: chart touch against scroll and tab swipe, and braking off the UI thread on a long
  recording, are shown only through `Runtime` touches. No recording of hundreds of rows or an hour's fixes was timed.
- A recording's map without a track was seen with drawn test tiles only. Its fling, glide and tile retry need `map::poll` in `lib.rs`
  (`rune-core`'s).
- Shown by snapshots only, no assertion: the braking map and its numbers, pace colours, the GPS gap mark, the range the trim passes
  to `replay`. The run scene has no old-app picture to compare with.
- The chart's tab-swipe opt-out is never exercised: neither report is a tab's own screen, so nothing swipes there.

## Checked

`cargo test -p app`: 96 passed, 4 ignored, with `rune-app` merged. `clippy --all-targets`: no warnings in the crate. rustfmt clean on the five files.
Every scene snapped dark and light, en and pt, at 412x915 and 360x640, the long ones also tall; compared with
`play/raw/{en,pt}/{history,results,charts}.png`. The snapshots predate two last edits that change nothing drawn (clippy).

## Shape

- `report::view(s, cx, fixes, speed, session, g)` is both reports. Its column is keyed by recording and track, and its
  `on_mount` reads the fixes, `along_lap`, `braking_zones` and `best_lap_along` once on `spawn_blocking`; a token in `report::Ui`
  drops a reply for a screen since left.
- Test data: `report::{drive, record, day, sessions}` make recordings in any store. `drive` is synthetic (a fix a second round
  a track): the mock GPS streams with real one-second sleeps, too slow to record from.
- `report::show` works a report out in place, for scenes: snapshots don't wait on `bg::run`.

## The recording map

- `report::arrived` traces the path on `saved_results.map`, which `State::enter` resets; only a session-less recording has one.
- Controls as the old app's: `Options { search: false, .. }` (layer, "My location", "Fit track"; nothing to locate on open).
- The map keeps its drags and the page's side margins don't scroll, so its height is 45% of the window but at least 400 pt less
  than it: otherwise at 360x640 it filled the whole scroll area. There a debug build, interrupted, leaves a 28 pt strip.
- Under `--snap`, a map needs `--at 1.5 --settle`: the first frame has no size for it.

## Differences from the old app

- With large text the tables wrap, then scroll sideways (g is the column that goes), a stat's value goes below its name, and the
  chart's numbers stop growing at 11.5 pt, its left margin 36 rather than 28 so that four digits fit.
- A wrapped splits line never starts with "·" (no-break space); more than three sectors go two to a line.
- At 360 pt six sectors with g-forces leave one split a line: tall, nothing clipped.

## Rune gotchas

- `virtual_rows` panics without `.growth(GrowthSpec::default())` on the same element.
- Grid tracks: `GridTrack::auto()`; auto columns share free space equally up to their max-content, unlike a browser table.
- `on_mount` runs again only on a remount: key the element by what it loads.
- A screen swapping one child tree for another needs keys, or Rune warns of unkeyed sibling shifts.
- After changing `rt.state` by hand between frames, use `rt.update`, so the next frame rebuilds.
