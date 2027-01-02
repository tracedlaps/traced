# Scaffold notes

## Not verified

- Nothing has run on a device or emulator. `src/platform/android/` only compile-checks: every call returns
  `Err("not on Android yet")` or nothing, apart from the data and cache dirs.
- The desktop window was never opened (`cargo run -p app` uses the real `~/.local/share/traced`), so file dialogs and
  `on_focus` -> `State::resume` are untried.
- `[profile.app-release]` was never built.
- Screens, recorder, `track_view`, map and update check are stubs.

## Done, and how it was shown

- `cargo test -p app` (28 pass, `layout`'s render test ignored), `cargo clippy -p app --all-targets` clean,
  `cargo check -p app --lib --target x86_64-linux-android`; `cargo test --workspace` passed once, before the later
  formatting and widget edits to `packages/app`.
- Theme scene snapped dark, light, Portuguese at 360 wide, and the welcome stub at 1.3x text; opened and compared with
  `main.css` and the old app's Tracks and History screenshots. Share card PNG rendered and opened.
- Tests cover: controls pressed and typed into through `Runtime`, `bg` delivering on the UI thread, store seeding and
  export/restore, preferences surviving a reload, both languages having every key, no colours outside `theme.rs`, every
  scene laying out at 360x640 and 412x915, `fetch` against a local server.

## Parity rows

| Row | State | What's left |
|---|---|---|
| A1 | partial | `shell` gates welcome/guide/route; `onboarding` is a stub |
| A2 | missing | `Route::tab()` says which tab to light; no tab bar (core) |
| A4 | partial | Escape -> `State::back`, unhandled passes on; untried on Android |
| A8 | partial | `resume()` takes `platform::take_incoming` and pushes Import; both ends stubbed |
| A9 | partial | `shell` pads safe area and keyboard, `widgets::page` caps at 480; untried on a device |
| A11 | partial | stored under the old keys and tested; live following of the device untried |
| A12 | done | `units.rs`, `i18n::local_date` |
| A13 | partial | ported; seeding and the no-store presets tested, renaming and recovery not |
| S2 | partial | `Storage::export/restore` tested; dialogs and screen missing |
| S6 | partial | `share::card_svg/card_png` done; screen missing |
| T1 | partial | one place for colours, enforced; the map and Android's launch window must read it |
| T2 | done | `--scene theme` |
| T3 | partial | one scene per screen; owners add their states |
| R*, L*, M*, H*, D* | missing | other agents |

## Contracts beyond or unlike `00-shared.md`

```rust
// bg.rs, beside `run`
pub fn post() -> Post;                 // Post: Clone + Send; send(FnOnce(&mut State)), wake()
pub fn spawn<T>(work) -> JoinHandle<T>; // streams and timers
pub fn drain(s: &mut State) -> bool;   // `poll`'s; pub fn set_waker(Waker) is `setup`'s

// state.rs
State { storage: Storage, saved_tracks: Vec<Arc<Track>>, recordings, recorder,
        releases: Option<Result<Vec<Release>, String>>, incoming: Option<PickedFile>, .. }  // `State.tracks` is the screen's Ui
State::{new, reload, launch, resume, check_updates, choose::<T: Choice>, set_onboarded, show}

// storage.rs: a cloneable handle, no global; move a clone into `bg` work
// platform/: `platform::Check` and `platform::Permission` (not `background::Check`)
// theme.rs: `p.map: MapColors`, `p.card: CardColors`; text styles are fns (`theme::body()`, ..)
// i18n.rs: `t!("key")`, `t!("lap-n", n: 3usize)`, `i18n::tr(key)`, `i18n::lang()`
// recorder.rs: `Recorder { recording, replaying, track, status, permission, guide }`, `locate()`
// widgets: `equal_row`, `Press::press_if(enabled, handler)`, `gallery`
// scenes.rs: `type Scene = (&str, fn(&mut State))`; `State::show(route)` sets one up
```

Also: `packages/app/rustfmt.toml` (`max_width = 140`; the repo has none, and the shared `ui` files are skipped).
`main.css` wasn't copied to `assets/`: nothing reads it. `Cargo.lock` moved `libc` 0.2.189 -> 0.2.192.
`ureq` is a dependency on every target, so the map can fetch tile bytes (`platform::fetch` is text only).

## Rune gotchas

- A border is drawn inside the box and takes no layout space. Where CSS has border and padding, pad by both.
- `cx.system_text_scale()` isn't applied to text. `theme::text_style` does it, so build every style through `theme`
  (never `TextStyle::new` elsewhere).
- Buttons in a `row` don't shrink: use `widgets::equal_row`, or `flex_wrap`.
- No dashed borders: `widgets::dashes` on a canvas.
- Typing in a test: `rt.click_by_role("textbox", label)`, then `rt.ime(Ime::Commit("x".into()))` and a frame.
- Files `rune-i18n`'s codegen reads are watched: `build.rs` writes them only when changed, or every build rebuilds.
- `ANDROID_NDK_HOME` is unset here (`NDK_HOME` is set), and `/usr/bin/cargo` has no Android targets; see the README.

## Hints

- Any `--flag` argument means an in-memory store and no `launch()`, so snapshots and scripts never touch user data.
- `layout::Layout`'s paths are private: `Layout::markup()` carries them as `d="..."` (outline, one per sector, arrows),
  which `Path::from_svg` reads; `gates` is public. From reading `layout.rs`, not tried.
- Android may recreate the activity under a running recording; keep the recording itself in a process global, not in
  `State` (not tried here).
