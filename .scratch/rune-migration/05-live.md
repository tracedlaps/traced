# 05 Speed, Tracks and Live

Stage 3. Worktree `rune-core`, branch `rune-core` (merge `rune-app` first). Parity rows L*, R1, R4, R7.

## Owns

`src/screens/{speed,tracks,live}.rs`, and what you own from 02.

## Build

From `views/{record,live,track_map}.rs` and `/home/pedro/dev/active/traced_rune/src/lib.rs`:

- Speed and Tracks with their shared start panel: GPS status, permission state, refusal, Open settings when blocked
  (parity R1: from the commit before `7aeb987`; see `play/raw/en/tracks.png`), Start.
- Live as in `play/raw/{en,pt}/live.png`, timed, untimed and replaying. The map takes the height left over: the session panel growing
  or shrinking must not change the follow map's scale. Fixed-width clocks and deltas, so nothing jitters.
- The g-dial as a widget: the welcome (08) uses it with fixed values.
- The replay's map without a track is `map::map` (04).

Scenes: every session state, follow and whole track, replay, no track, no accelerometer, calibrating, ended, small screen (360×640),
large text. Tests: a mock session driven to its results by touch; rebuild count over a lap.
