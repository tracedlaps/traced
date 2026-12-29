# 09 End to end on the emulator

Stage 4, after everything is merged. Worktree `rune-app`, branch `rune-app`. You own the emulator, `packages/app/android/**`,
`build-android.sh`, `src/platform/android/**`, and the Status column of `parity.md`.

Walk every row marked ✓ in **Emu** on `traced_test` with a debug build, then the main path again on a release build, as a user would:
touches, the system's own dialogs, real rotation, real back gestures. Look at every screenshot.

Main path: fresh install → welcome → grant permissions → draw a track, save → record it with positions fed through `adb emu geo`
along that track for at least two laps, screen off for part of it → stop → results → replay → share → backup → delete → restore.

Also: location denied, then blocked, then granted from Settings; Android killing the app mid-recording, then recovery; the network
off and on in the editor; Portuguese and light theme; large font; back from every screen.

**Upgrade**: install the Dioxus app (build it from `packages/mobile`, or an APK already in the main checkout's `target/dx`), make a track,
a recording and settings, then install the Rune app over it. Everything must still be there.

Performance on Live with the mock drive: frame times (`dumpsys gfxinfo` or Rune's own counters), CPU, memory, cold start. An emulator only
shows gross problems: say so.

Fix what is in your files. For the rest, report: steps, expected, seen, screenshot path, likely file. Fill Status with
`ok (emulator)`, `ok (headless)`, `broken: …` or `untested: why`. An emulator can't show OnePlus/OPPO battery behaviour or real GPS and
vibration: list what Pedro must check on a phone.
