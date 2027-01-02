# Parity checklist

The definition of done. **Owner** builds and tests the row headlessly; **Emu** marks rows that must also be seen on the emulator.
The source files win over this summary where they say more. Status is filled in by the emulator and review agents.

## App shell (core)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| A1 | Welcome until the `onboarded` setting is `1`, then the tabs, opening on Speed | ✓ | ok (emulator) |
| A2 | Five tabs in order: History, Tracks, Speed, Editor, Settings. The active one is raised in an accent circle; sub-screens light their parent tab (saved results → History, share → Tracks, all editor screens → Editor) | | ok (emulator) |
| A3 | Sideways drag on a tab's own screen follows the finger, resists past the ends (÷5), switches past min(80, width/4), then slides in from the other side. Not from maps, the lap chart or text fields; a vertical drag scrolls | ✓ | ok (emulator) |
| A4 | Android back goes back one screen; from the first it moves the app to the background without finishing it | ✓ | ok (emulator) |
| A5 | Red bar "back to live/replay" on every tab while recording; else an accent bar offering an update, until followed or on Settings | | ok (emulator): red bar; ok (headless): update bar |
| A6 | Live is full screen, without tabs | | ok (emulator) |
| A7 | The background guide takes the screen's place, above the tabs | ✓ | ok (emulator) |
| A8 | A file opened from another app goes to the Editor and imports, on cold start and while running | ✓ | ok (emulator) |
| A9 | Edge to edge: content clears the status bar, cutout and navigation bar; fields stay visible above the keyboard. Content at most 480 pt wide, except maps | ✓ | ok (emulator); with the keyboard up in landscape the map's buttons cover the search field |
| A10 | Rotation, dark mode, font scale and language changes keep the screen, its input and a running recording | ✓ | ok (emulator); in landscape Live's clock is below the fold |
| A11 | Choices saved in the store: units, language (system/en/pt), theme (system/light/dark), live map; "system" follows the device live. Reloaded after a restore | ✓ | ok (emulator) |
| A12 | Dates in the chosen language; metric and imperial formats exactly as `units.rs` | | ok (headless) |
| A13 | Presets seeded into an empty store, renamed by `PRESETS_VERSION`; an unfinished recording recovered on launch; without a store the app runs on the presets | | ok (emulator): recovery; ok (headless): the rest |

## Recording (core)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| R1 | Start asks for the location permission if needed; refusals (denied, blocked, location off, no GPS) are explained under the GPS status, and a blocked permission offers Settings. This panel was dropped by accident in `7aeb987`: take it from `7aeb987^:packages/mobile/src/views/record.rs` | ✓ | ok (emulator); "location is off" stays until Start is tapped again; "no GPS": untested, the emulator has one |
| R2 | Records with a track (timed) or without (speed only), journalling each fix and sample as it arrives | ✓ | ok (emulator) |
| R3 | Foreground service, notification and wake lock while recording; carries on with the screen off or app in the background | ✓ | ok (emulator) |
| R4 | Start disabled while recording or capturing | | ok (headless) |
| R5 | Stop finishes in the background, saves, and opens Results ("finishing" until ready) | ✓ | ok (emulator) |
| R6 | Reference lap and last g-alignment loaded at start | | ok (emulator): reference lap; ok (headless): g-alignment |
| R7 | Replay of a saved recording, optionally trimmed to its timed part, at 1/2/5/10×, never saved; ends back on its results | | ok (emulator) |
| R8 | Strict phones see the background guide on Start until allowed or skipped; a killed recording shows it on the next launch; "Done" says so if it still isn't allowed | ✓ | ok (emulator) |
| R9 | Fused location, falling back to `LocationManager`; status text shows source, satellites and accuracy | ✓ | ok (emulator); satellites: untested, the emulator reports 0 |
| R10 | Mock drive on the desktop, and in debug Android builds from Settings → Developer | ✓ | ok (emulator) |

## Speed, Tracks, Live (live)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| L1 | Speed: idle 0 with the unit, Start | | ok (emulator) |
| L2 | Tracks: cards with name, length, sectors, PB, tags and a thumbnail; selection; Edit, Share, Start. Empty state | | ok (emulator) |
| L3 | Live: speed, top/average/distance; the layout doesn't jump as digits change | | ok (headless) |
| L4 | G-dial: rim, bowl, spokes, g per side, peak arcs, ball gliding opposite the acceleration; grey with "calibrating" until aligned; absent without an accelerometer | | ok (emulator): mock drive; real sensors: untested, needs a phone |
| L5 | Track map: following (close-up fading at the edges, still dot, track gliding, scale fixed by width) or whole track (dot glides); tap switches and is remembered; the current sector highlighted; gates and arrows; glide shortened by replay speed; waits at the start gate for the first fix | | ok (emulator); the whole-track view cuts the stroke at top and bottom |
| L6 | Session panel: waiting / lap n with clock, live delta, sector clock in the sector's colour / finished; last sector, last lap with deltas; best | | ok (emulator) |
| L7 | Replay: speed buttons, whole-path map without a track, "replay ended", End replay | | ok (emulator) |
| L8 | GPS status note, "GPS ended", Stop; without a recording, a link to Tracks | | ok (emulator); ok (headless): "GPS ended", link to Tracks |
| L9 | 60 fps, no view rebuild per fix or sample | ✓ | ok (emulator): 60 fps, p99 25 ms in replay; a phone: untested |

## Map and editor (map)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| M1 | Pan, inertia, pinch and wheel zoom to 19; Esri satellite and OSM streets with their attributions; toggle | ✓ | ok (emulator) |
| M2 | Fits the track on open (padding 48, zoom ≤ 18), Fit button; "my location" from the app's GPS; opens on the location when there is no track | ✓ | ok (emulator); a point tapped before the location comes is left behind |
| M3 | Place search (Nominatim, up to 5 results, none found, failure) | ✓ | ok (emulator); the map's buttons cover the end of a long list |
| M4 | Draw: tap adds a point, drag moves it (the map stays), midpoint handles insert (only on segments ≥ 64 pt), tap selects, Delete point | ✓ | ok (emulator) |
| M5 | Place start, finish and sector gates on points; closed loop or not; Reverse (an open track's gates swap); Undo (not of name and tags) | | ok (emulator) |
| M6 | The track over the map: sectors, gates, arrows; summary "length · sectors", or why it doesn't build | | ok (emulator) |
| M7 | Name; tags added by comma, Enter or leaving the field; removed by tap; other tracks' tags suggested | ✓ | ok (emulator) |
| M8 | Save (re-times recordings when gates move), Cancel/Discard, Delete with the number of recordings lost; moving gates or deleting locked while that track records | | ok (emulator); ok (headless): locked while recording |
| M9 | Editor tab: create, record, import (CSV, GPX, KML; errors name the file and line), edit a saved track | ✓ | ok (emulator) |
| M10 | Record a track: traces the drive on the map, following; Stop simplifies, names it after the street, opens the editor; errors with Try again / Open settings; leaving discards | ✓ | ok (emulator) |
| M11 | Recording and replay maps: path, the part behind in colour, gliding dot, follows until panned | | ok (emulator) |

## History and results (reports)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| H1 | History, newest first: track, date, laps and best or why none, PB, distance, top speed, interrupted. Empty state | | ok (emulator) |
| H2 | Saved results: replay (with trim), interrupted note, delete with confirmation, blocked while replaying; map when it has no track; debug builds can change the track | | ok (emulator); ok (headless): blocked while replaying, changing the track |
| H3 | Stats, g-force peaks, "personal best" | | ok (emulator) |
| H4 | Lap table: time, GPS gap mark, delta to PB, splits, g per lap; tapping a lap shows it; fastest clean lap first | | ok (emulator) |
| H5 | Track map with numbered braking zones and the PB's braking points | | ok (emulator) |
| H6 | Speed and elevation charts by distance: PB dashed, zones shaded and numbered, round axis steps, touch reads both values; vertical drags scroll | ✓ | ok (emulator) |
| H7 | Braking table: place, speeds, peak g, metres against the PB with pace colours | | ok (emulator); ok (headless): metres against the PB |

## Settings, sharing, welcome (settings)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| S1 | Units, language, theme and live-map choices, applied at once | | ok (emulator) |
| S2 | Backup: export to a chosen file; restore with a warning, disabled while recording; outcome or error shown | ✓ | ok (emulator) |
| S3 | Welcome again; safety notice | | ok (emulator) |
| S4 | Updates: version; checking / none / failed with Try again / newer releases with notes in the chosen language and Install. `play` builds show only the version | ✓ | ok (emulator): latest, failed, Try again; ok (headless): newer releases; installing one: untested, none is newer |
| S5 | Developer switches in debug Android builds | | ok (emulator) |
| S6 | Share: card preview, with best lap, with GPX, Share sheet, save image, save GPX; outcome shown | ✓ | ok (emulator) |
| S7 | Welcome: three illustrated pages with dots and Skip, the safety notice (not skippable), then location and notifications, each only if still needed and explained before Android asks | ✓ | ok (emulator) |

## Android (android)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| D1 | Installs over the Dioxus app (same id, key, versionCode scheme) keeping tracks, recordings, settings and a pinned launcher icon | ✓ | ok (emulator) |
| D2 | Permissions: fine location, notifications (13+), foreground service (location), wake lock, battery exemption, internet; install packages only outside Play | ✓ | ok (emulator) |
| D3 | Launcher icon (adaptive, monochrome), name "Traced", launch window in the theme's background | ✓ | ok (emulator) |
| D4 | `.gpx` opened or shared from other apps; `singleTask` | ✓ | ok (emulator) |
| D5 | `build-android.sh`: debug APK, signed release APK, Play AAB with the `play` feature and symbols; 16 KB pages; target API 36, min 26 | ✓ | broken: the release workflow still builds the old app (Pedro's decision); APK ok (emulator), signed AAB built, not installed |

## Theme and tooling (core)

| # | Behaviour | Emu | Status |
|---|---|---|---|
| T1 | Changing the accent (or any colour) is a one-line edit in `theme.rs`, reaching every screen, the map, the share card and Android's launch window | | ok (headless) |
| T2 | `cargo run -p app -- --snap out.png --scene theme` shows the palette and every widget | | ok (headless) |
| T3 | Every screen has headless scenes, and the app runs headless from tests | | ok (headless) |
