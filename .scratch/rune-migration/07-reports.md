# 07 History and results

Stage 3. Worktree `rune-reports`, branch `rune-reports`. Parity rows H*.

## Owns

`src/screens/{history,saved_results,results,report,lap_chart}.rs`.

## Build

From `views/{history,results,lap_chart}.rs`; the braking map is `track_view` with zones on top, a recording's map is `map::map`
with search and location off.

- Loading fixes and finding braking zones is slow on a long recording: do it once per recording or lap, off the UI thread, showing
  the rest meanwhile. Never per rebuild.
- History can hold hundreds of recordings: only visible rows are built.
- The chart: touch and drag sideways reads values without a view rebuild; vertical drags scroll the page; the tab swipe leaves it alone.
- Tables fit 360 pt with g-forces and six sectors: check the old app's behaviour and don't clip.

Test data: recordings made with the mock over the presets, into a temp store (a helper in your files; other agents may use it).
Scenes: history full, empty, interrupted; results timed, untimed, no laps, new PB, GPS gap, open track (run), with and without g and altitude,
chart being read, delete confirmation, finishing. Compare with `play/raw/en/{history,results,charts}.png`.
