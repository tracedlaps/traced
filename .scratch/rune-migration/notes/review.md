# Independent review

Of `rune-app` at `0ad7a65`; the sources of 1, 2, 4, 5 and 6 were looked at again in `2af1970` and are unchanged in what matters.
No lost recording, blocked frame or missing screen was found. `confirmed`: run here, or read off a snapshot, or a plain fact of the files.
`suspected`: from reading. Paths are from the repo root. The probes were removed; nothing else was changed.

## Findings

1. **Releases still ship the Dioxus app.** D5. `confirmed` (files). `.github/workflows/release.yml:22,44` checks `packages/mobile`'s
   version and runs its `build-android.sh`, so the next `v*` tag publishes the old app. Fix: point both at `packages/app`, and keep
   `dioxus-cli`: `scripts/publish-web.sh` builds the site with it. If that's left for the merge on purpose, write it down.

2. **Once it does, the site's download breaks.** D5. `confirmed` (files, `gh release create --help`; no release made).
   `packages/app/build-android.sh:13` makes `traced-github-release.apk`; the old script made `traced.apk`. In
   `gh release create "$APK#traced.apk"` what follows `#` is only a label: the file keeps its name. `packages/web/src/main.rs:14` links to
   `releases/latest/download/traced.apk`, a 404 then. The app's own updater takes any `.apk`, so it's fine.
   Fix: have the script copy the release APK to `traced.apk` and print that path (or do it in the workflow).

3. **A location that arrives late moves another track's map.** M2. `confirmed`, on the mock with its reply held up 0.7 s.
   `packages/app/src/map/mod.rs:555` (`find_me`) and `:581` (search) give the reply to whatever map `get` finds by then, and the editor
   has one for every track. New track (it asks for the location by itself, and waits up to 20 s for a fix) -> Cancel -> open a saved
   track -> the fix comes: the map jumps to the phone at zoom 17 and the track is gone from view. With no fix, "Couldn't find your
   location." shows on that track. The old request died with its screen. A late search result does the same (from reading).
   Fix: an id per `Map`, compared before the reply is applied, as `report`'s token does.

4. **Large text cuts results off.** H3, H4, A9. `confirmed` by snapshots. `packages/app/src/screens/report.rs:206`: the lap table's columns
   don't get narrower than their words, so with g-forces and three sectors it widens the whole report past the screen, and that doesn't
   scroll sideways. At 360 wide and a text size of 1.3 the end of "0.43 g · 0.47 g" is lost; at 1.5 the g column too. Slightly at 412 and 1.5.
   `--scene results --size 360x640 --text-scale 1.3 --at 1.5 --settle`. Fix: let the table alone scroll sideways, or keep the report's
   column at the width it's given.

5. **The update bar is cut at both ends.** A5. `confirmed` by snapshots. `packages/app/src/screens/shell.rs:99`: the words say `.wrap()` but
   aren't made to fit. Portuguese at 360 wide from a text size of 1.15, at 412 from 1.3; English at 360 from 1.5. The old bar wrapped.
   `LANG=pt_PT.UTF-8 .. --scene shell-update --size 360x640 --text-scale 1.3`. Fix: `.align(Align::Center).shrink()`, as `widgets::face`.

6. **Back after saving an imported or recorded track opens an empty editor.** M9, A4. `confirmed`. `packages/app/src/screens/editor.rs:142`
   puts it on `Route::NewTrack`, whose editor starts afresh on Back. Import -> Save -> Back: a blank new track, which also asks for the
   location. The old app went back to the Editor tab's list. Fix: when saved, put `Tracks` in place of an unsaved draft's route.

7. **Place and street names may come in another language.** M3, M10. `suspected`. The old WebView sent the phone's `Accept-Language`;
   `StoragePlugin.kt`'s `get` and `platform/desktop.rs`'s `fetch` send none, so Nominatim answers with local names.
   Fix: `&accept-language={i18n::lang()}` in both URLs of `packages/app/src/map/search.rs`.

8. **"Approximate" location.** R1. `suspected`, for the emulator. `GpsPlugin.kt` now asks for fine and coarse together, so Android offers
   "Approximate". Fine is still missing then, and the refusal says only "Location permission denied". Check that Start asks again, or offers Settings.

9. **The recording's notification is in English whatever the language.** R3, and the rule on words. `confirmed` (file), as the old app.
   `RecordingService.kt`.

Smaller differences from the old app, for a decision, not bugs: a restored backup without `onboarded` shows the welcome at once; "my
location" and search jump where Leaflet flew; going back to Results during a later recording shows the previous results, not "Recording in progress".

## Shorter

- `packages/app/src/map/tests.rs` (about 600 lines) drives a `Demo` of its own behind an unsafe pointer, because `State` had no map when it
  was written. It has now: the tests could use the editor's and the results' maps.
- The layout's markup is parsed back into paths twice: `map/overlay.rs:33` and `track_view.rs:81`. One function, or public paths on `Layout`.
- "length · sectors" is worked out three times: `screens/editor.rs:186`, `screens/tracks.rs:43`, `screens/share.rs:66`.
- `recorder::waypoint` is written out again in `screens/capture.rs:52` and `screens/report.rs:93`.
- The User-Agent is in both `map/tiles.rs:138` and `platform/desktop.rs:19`.
- `widgets::chip` and `suggestion` end in the same line; `backup` and `share` keep and show the same `status`.
- Test helpers `says` (4 files), `drag` (3) and `frames` (2) belong in `lib.rs`'s `test`. `speed`, `history` and `results` keep an empty `Ui {}`.

## Rules

No colour outside `theme.rs`. The details inside some errors are English in both languages ("A cópia falhou: notes.txt: not a Traced
backup"), as before; other words are all translated. Rune is pinned to one revision for both crates, no public
function is unused, and no text of the old app is lost (the only unused keys are those built at run time). A search found no key file or password in the tree.

## Parity

`met` is headless only: by the crate's tests, a scene seen here, and both sources read side by side. `emu`: needs the emulator for the rest.

| Rows | Status |
|---|---|
| A1 | met (headless), emu |
| A2 | met (headless) |
| A3 | met (headless), emu |
| A4 | not met: Back after saving an import (6); the rest met, emu |
| A5 | not met: update bar cut with large text (5) |
| A6 | met (headless) |
| A7, A8 | met (headless), emu |
| A9 | not met: results cut with large text (4); insets need the emulator |
| A10 | needs the emulator |
| A11 | met (headless), emu |
| A12, A13 | met (headless) |
| R1 | met (headless), emu: "Approximate" too (8) |
| R2 | met (headless), emu |
| R3 | needs the emulator |
| R4 | met (headless) |
| R5 | met (headless), emu |
| R6, R7 | met (headless) |
| R8 | met (headless), emu |
| R9 | needs the emulator |
| R10 | met (headless), emu |
| L1, L2, L3, L4, L5, L6, L7, L8 | met (headless) |
| L9 | needs the emulator: rebuilds are counted, frame rate isn't measured |
| M1 | met (headless), emu |
| M2 | not met: a late location moves another map (3) |
| M3 | met (headless) but for the language of names (7), emu |
| M4 | met (headless), emu |
| M5, M6 | met (headless) |
| M7 | met (headless), emu |
| M8 | met (headless) |
| M9 | not met: Back after saving an import (6); import itself met, emu |
| M10 | met (headless) but for the language of the street (7), emu |
| M11 | met (headless) |
| H1, H2 | met (headless) |
| H3, H4 | not met: cut with large text on a narrow screen (4); met at the normal size |
| H5 | met (headless) |
| H6 | met (headless), emu |
| H7 | met (headless) |
| S1 | met (headless) |
| S2 | met (headless), emu |
| S3 | met (headless) |
| S4 | met (headless), emu |
| S5 | met (headless); seen on the desktop, not in an Android build |
| S6, S7 | met (headless), emu |
| D1, D2, D3, D4 | needs the emulator |
| D5 | not met: the release workflow (1, 2); the builds themselves not run here |
| T1, T2, T3 | met (headless) |

## Checked

- `cargo test -p app` at `0ad7a65`: nothing failed; 6 ignored (five print or draw things, one was waiting on a merge).
- Three throwaway tests for 3 and 6, and one timing: a rebuilt History frame took 6.5 ms with 10 recordings and 9.5 ms with 300, unoptimised.
- All 75 scenes in dark and light, en and pt, at 412x915 and 360x640: 600 snapshots, none failed. Looked at: en dark and pt light at
  412x915, pt dark at 360x640, every scene at a text size of 1.5, and the long ones 2100 tall. The other sets were only made, not looked at.
- Those against `packages/mobile/play/raw/en`; the Portuguese ones weren't opened.

## Not checked

- Anything on a device: dialogs, the service, GPS, sensors, Back, the keyboard, rotation, share sheet, installer, real tiles, frame rate.
- `build-android.sh`, the `play` feature, clippy, the desktop window, the real GitHub, changelog and Nominatim.
- An hour-long recording: opening its report, replaying it, or timing it again after its gates moved.
- The markup of `packages/web` and the store's pictures (`packages/mobile/play`), which still come from the old app.
