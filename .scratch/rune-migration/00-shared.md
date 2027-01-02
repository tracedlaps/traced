# Rune migration: shared spec

Every agent reads this, then its own spec, then the rows of `parity.md` it owns.

## Goal

Replace the Dioxus mobile app (`packages/mobile`) with a Rune app (`packages/app`) that does everything it does:
same features, same data, same look, same permissions, English and Portuguese. `parity.md` is the definition of done.
The Dioxus app stays in the repo, untouched, as the reference; removing it and switching the release pipeline is
Pedro's decision, later.

"Done" means shown working, not written: a headless test or snapshot for behaviour, the emulator for anything Android.

## Sources of truth

| What | Where |
|---|---|
| Behaviour | `packages/mobile/src/**`, `packages/ui/src/{editor,map,draft,layout}.rs`, `packages/ui/src/map.js` |
| Look | `packages/mobile/assets/main.css`, `packages/ui/assets/map.css`, screenshots in `packages/mobile/play/raw/{en,pt}/*.png` (1080 px wide, 2.625 px per point) |
| Android | `packages/mobile/android/**`, `Dioxus.toml`, `build-android.sh` |
| Domain words | `CONTEXT.md` |
| Rune | `~/.cargo/git/checkouts/rune-c9b805e9ed8a3730/1278374/`: `AGENTS.md`, `crates/rune/README.md`, `ANDROID.md`, `docs/api-index.md` (grep it), `examples/` |
| Working Rune code of ours | `/home/pedro/dev/active/traced_rune` (Live screen), `/home/pedro/dev/active/traced_rune_editor` (map editor, i18n) |

Your knowledge of Rune's API is probably wrong or absent: it is pre-release. Look every call up in `api-index.md` or an example.
The prototypes, the main checkout and everything outside your worktree are read-only.

## Rune is pinned

- One revision, `1278374fff561979dca99913f53e0e71ef933fdb`, the one the prototypes validated, written once in the root
  `Cargo.toml` under `[workspace.dependencies]` (`rune`, `rune-i18n`); crates use `workspace = true`.
- The Kotlin host (`dev.rune.*`) is compiled from that same checkout, found through `cargo metadata`. Never copy it into the repo.
- Don't bump, fork, patch or vendor Rune. Work round a bug, and record it in your notes.

## Architecture

```
packages/app/
  build.rs              Fluent files (packages/ui/i18n) -> rune-i18n catalogs, as in traced_rune_editor
  build-android.sh      debug / --release / --aab, same flags as packages/mobile's
  android/              Gradle project: activity, plugins, manifest, resources
  assets/  tracks/      copied from packages/mobile
  src/
    lib.rs              modules, `spec()`, `start()`, `rune::android_main!(start)`
    main.rs             desktop binary
    state.rs            `State`, `Route`, `Nav`
    theme.rs            every colour, text style and size
    i18n.rs prefs.rs units.rs tracks.rs storage.rs recorder.rs update.rs share.rs
    bg.rs               async work off the UI thread
    platform/           mod.rs (the seam), desktop.rs, android/
    widgets/            shared controls
    track_view.rs       a track drawn on a canvas
    map/                slippy map
    screens/            one file per screen
    scenes.rs           headless scenes, gathered from the screens
```

- `packages/app`, package `app`, `[lib] name = "traced_app"` (cdylib + rlib), edition 2024, a workspace member, version `0.9.0`.
- `draft.rs` and `layout.rs` are Dioxus-free: include them with `#[path = "../../ui/src/…"]`. Don't depend on the `ui` crate
  (it pulls in Dioxus) and don't move its files: they are Pedro's uncommitted work.
- `traced_core` is used as is. If it truly must change, say why in your notes and keep it additive.
- Root `[profile.*]` changes must not alter the web or Dioxus builds: use a named profile for the app's release.

### Rules

1. **The UI only displays.** Timing, metrics and geometry come from `traced_core` snapshots. No accumulating state across fixes.
2. **Push, not poll.** `watch` channels wake Rune's `poll` through the `Waker`. The only timer is the 10 Hz lap/sector clock.
   Values that change per fix or per sample (speed, stats, clocks, delta, g-ball, map dot) are `Live`/`LiveText`/`canvas_with_live`
   bindings and must not rebuild the view.
3. **Every colour lives in `theme.rs`.** Elsewhere there are no hex values or colour constructors; a test enforces it.
4. **Every text goes through `t!`** with a key from the `.ftl` files. New keys only if the old app had no text for it, in both languages.
5. **Nothing blocks the UI thread**: JNI calls that wait on the user, network, image encoding and big queries go through `bg`.
6. **A recording never depends on the UI running.** It must carry on, and be journalled, with the screen off or the app in the background.
7. Colours: sector colours are identity only. Green, red, purple and yellow mean pace.
8. **Concise code** (Pedro's rule): the shortest clear version, no speculative options, no unused code, short doc comments
   that say why. Match the style of the existing crates (`max_width` about 140, builder chains).
9. Accessible: controls carry `role` and `label`; touch targets at least 40 pt.

### Contracts between agents

Fixed here so work can run in parallel. The scaffold creates them; changing one means messaging the owner through the
orchestrator, not editing another agent's file.

```rust
// theme.rs
pub struct Palette { pub bg, fg, muted, line, accent, on_accent, stop, ahead, behind: Color, pub sectors: [Color; 4], /* map and card colours */ }
pub const LIGHT: Palette; pub const DARK: Palette;
pub fn theme(s: &State, cx: &Cx<State>) -> &'static Palette;   // the preference, else the system's

// bg.rs: one tokio runtime for the app's lifetime
/// Runs `work` off the UI thread, then `done` on it. Survives leaving the screen that started it.
pub fn run<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static, done: impl FnOnce(&mut State, T) + Send + 'static);

// state.rs
pub enum Route { History, SavedResults(Uuid), Speed, Tracks, ShareTrack(Uuid), Import, NewTrack, RecordTrack, EditTrack(Uuid), Results, Settings, Live }
impl State { pub fn push(&mut self, r: Route); pub fn replace(&mut self, r: Route); pub fn back(&mut self) -> bool; pub fn route(&self) -> &Route; }
// `State` holds shared data (prefs, tracks, saved recordings, recorder, latest release, incoming file)
// and one `pub <screen>: screens::<screen>::Ui` (Default) per screen; entering a route resets that screen's Ui.

// screens/<name>.rs: shell guide speed tracks live editor import capture history saved_results results report lap_chart settings backup updates share onboarding
#[derive(Default)] pub struct Ui { .. }
pub fn view(s: &State, cx: &mut Cx<State>) -> El;
pub const SCENES: &[(&str, fn(&mut State))];        // one per state worth seeing

// platform/mod.rs: same signatures from desktop.rs and android/
pub const OFFLINE: &str; pub const CAN_SHARE: bool;
pub fn data_dir() -> Option<PathBuf>;
pub fn cache_dir() -> Option<PathBuf>;
pub fn take_incoming() -> Option<PickedFile>;
pub async fn pick_file() -> Result<Option<PickedFile>, String>;
pub async fn save_file(path: PathBuf, name: String) -> Result<bool, String>;
pub async fn share_files(files: Vec<PathBuf>, title: String) -> Result<(), String>;
pub async fn fetch(url: String) -> Result<String, String>;
pub async fn install_update(url: String) -> Result<(), String>;
pub mod gps        { pub struct DeviceGps; /* new, permission, request_permission, location_enabled, stream(force_lm), status, open_app_settings: as AndroidGpsProvider */ }
pub mod imu        { pub struct DeviceImu; /* new, stream: as AndroidImu */ }
pub mod background { pub struct Background; pub struct Check; /* new, check, set_recording, request_notifications: as AndroidBackground */ }

// map/mod.rs: used by the editor, capture, a recording's map and a replay's
pub struct Map { .. }                                // camera, layer, search, gestures; Default
pub struct View { .. }                               // the same fields as packages/ui/src/map.rs's `View`, `overlay` being a track
pub enum MapEvent { TapMap(Waypoint), TapMarker(usize), Drag(usize, Waypoint), Insert(usize, Waypoint) }
pub struct Options { pub locate: bool, pub search: bool }
pub fn map(m: &Map, v: &View, o: Options, get: fn(&mut State) -> &mut Map, on: fn(&mut State, MapEvent)) -> El;
```

Exact lifetimes and helper names are the scaffold's to settle; the shapes above are not.

## Data compatibility

The Rune app installs over the Dioxus one and finds everything in place:

- application id `com.tracedlaps.app`, same signing key, `versionCode = major*10000 + minor*100 + patch`
- `filesDir/traced.db`, same `Store`; setting keys `units`, `language`, `theme`, `live-map`, `onboarded`, `presets` and their values
- `BackgroundPlugin`'s SharedPreferences names
- desktop data in `~/.local/share/traced`: **tests, scenes and snapshots never open it** (an in-memory or temp store instead)

## Working

- Your worktree and branch are named in your prompt. Commit there in small Conventional Commits (`feat(app): …`), staging only
  your own paths, never `git add -A`. Use the attribution lines your own instructions give. **Never push**, never touch
  another branch or worktree, never rewrite history.
- Edit only the files your spec says you own. If you need something elsewhere, put it in your report.
- Shell: `cd` is aliased to zoxide, so use absolute paths or `builtin cd`. Rust with Android targets needs
  `export PATH=$(echo ~/.rustup/toolchains/stable-*/bin):$PATH`; `kotlinc` is in `~/.local/opt/kotlinc/bin`, `rune` in `~/.local/bin`.
- One cargo build or run at a time on the whole machine, across all agents: more throttles the SSD. Put
  `/home/pedro/dev/active/traced/.claude/worktrees/one` before every `cargo`, `build-android.sh` and test binary; it waits for
  the others (run it in the background meanwhile; never nest it). Batch edits, test by filter, the whole suite once at the end.
  `export CARGO_BUILD_JOBS=4`. Build only `-p app`.
- Android: only the agent whose spec says so uses the emulator, only the AVD `traced_test`, always `adb -s emulator-5580`.
  Never touch the AVD `Pixel_10` (Pedro's data) or a physical phone.
- Release signing uses `~/.config/traced/release.jks`; the script reads it. Never print, copy or commit it or its password.
- Network: only the services the app itself uses, lightly.
- No sub-agents.

### Verify before you report

1. `cargo test -p app` and `cargo clippy -p app --all-targets` clean, no new warnings.
2. For each scene you own, snap it at 412×915, dark and light, English and Portuguese, **open the PNG and look at it** next to
   the old app's screenshot or CSS. Fix clipping, overflow and misalignment. Keep PNGs out of git (`target/snaps/`).
3. Drive the interactions with `Runtime` touches in tests, not only by calling handlers.

### Report

Write `.scratch/rune-migration/notes/<agent>.md` (committed): what works and how it was shown; the parity rows with
`done` / `partial` / `missing` and why; Rune gotchas others should know; anything you'd ask Pedro. Your final message is a
short version of that, with failures and untested parts first. Never call something verified that you didn't run.
