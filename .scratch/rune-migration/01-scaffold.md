# 01 Scaffold

Stage 1, alone. Everyone else branches from your result, so its value is that it compiles, its contracts are real, and
nobody has to edit a shared file later. Worktree `rune-app`, branch `rune-app`.

## Owns

The whole of `packages/app`, the root `Cargo.toml` and `Cargo.lock`, for this stage only.

## Build

1. The crate as laid out in `00-shared.md`, in the workspace, Rune pinned in `[workspace.dependencies]`. Copy `assets/` and
   `tracks/` from `packages/mobile`. Features: `play` (as in the mobile crate). A named release profile (thin LTO, one codegen
   unit; symbols kept until the Android script strips them). Dev builds must be usable without slowing or changing the other crates.
2. Every module and contract in `00-shared.md`:
   - `theme.rs`: complete. Colours of `main.css`, `map.css` and the share card, light and dark, plus text styles (tabular
     figures where the CSS has them) and shared sizes. Sector and pace colours commented as such.
   - `i18n.rs`: complete, from `traced_rune_editor` (`t!`, build-time key check), plus `local_date` (chrono locales) and runtime
     keys where the old app builds one (`t!(&format!("{}-{value}", KEY))`).
   - `prefs.rs`, `units.rs`, `tracks.rs`, `share.rs` (card SVG and PNG): complete, with their existing tests.
   - `storage.rs`: complete, on `platform`. The store is replaceable in tests and scenes (in-memory or temp): they never open the user's.
   - `bg.rs`: complete, with a test that `done` runs on the UI thread and that work outlives its screen.
   - `state.rs`: `State`, `Route`, `Nav` working (push, replace, back), a `Ui` per screen.
   - `platform/`: `mod.rs` with the exact signatures, `desktop.rs` complete (`rfd` dialogs, `ureq` fetch, no GPS, IMU or service),
     `android/mod.rs` a compiling stub with the same signatures.
   - `widgets/`: complete, drawn from the CSS: heading, body/small/note/error text, button (primary, secondary, stop, link; disabled),
     row, section, stat list, field, checkbox, select, segmented choice, tag and removable tag, card, bullet list, icon
     (`icons.rs` paths), empty state, scroll area. Focus, press and disabled states. Lists of children, not one-off builders.
   - `track_view.rs`, `recorder.rs`, `update.rs`, `map/`, every screen: compiling stubs with their contracts (a screen shows its title).
3. `scenes.rs`: gathers each screen's `SCENES`; global flags or scenes to choose dark/light and en/pt. A `theme` scene shows the
   palette and every widget in every state.
4. Tests: key coverage in both languages; no colour outside `theme.rs`; every scene builds and lays out without panicking in both
   themes and languages; contracts of `Nav`.
5. `packages/app/README.md`: run, test, snapshot, change a colour. Short.

## Done when

`cargo test -p app`, `cargo clippy -p app --all-targets`, `cargo test --workspace` pass; `cargo check -p app --lib --target
x86_64-linux-android` passes with the NDK (say how in the README: the Android agent needs it); the `theme` scene looks like the
old app in both themes. List in your notes the headless commands others will use, and every Rune API you had to work round.
