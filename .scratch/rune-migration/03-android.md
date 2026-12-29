# 03 Android shell

Stage 2, alongside Core (02) and Map (04). Worktree `rune-android`, branch `rune-android`. Parity rows D*.
You own the emulator.

## Owns

`packages/app/android/**`, `packages/app/build-android.sh`, `src/platform/android/**`. `src/platform/mod.rs` only if a signature is wrong: say so.

## First, the risk

Before writing anything: create the AVD `traced_test` from the installed system image (own data, own port:
`emulator -avd traced_test -port 5580 -no-window -no-audio -no-boot-anim`), boot it, and run the stage 1 app or a prototype on it.
If Rune can't draw there, try the other `-gpu` modes; if none works, stop and report with the logs, since every check after depends on it.

## Build

- **Gradle project**, APK and AAB. `rune-cli` packages without Gradle and can't make an AAB or take Maven dependencies (Fused location),
  so use plain Gradle, as `/home/pedro/dev/active/traced_gpui/android` does. Rune's Kotlin host is a source directory from the pinned
  checkout, located by the build script with `cargo metadata`. Flavours `github` and `play`: only `github` may request
  `REQUEST_INSTALL_PACKAGES`. Rust classes looked up by name survive shrinking (or don't shrink). Compile and target API 36, min 26.
- **`MainActivity : RuneActivity`**: permission results, file picker and saver, incoming `VIEW`/`SEND` (`StoragePlugin.receive`,
  `singleTask`), everything `packages/mobile/android/MainActivity.kt` does. `RuneActivity` is a plain `Activity`: no
  `registerForActivityResult`; its own request codes must not clash with yours. Keep an alias named `dev.dioxus.main.MainActivity` for
  the launcher entry, so icons pinned by the old app survive the upgrade.
- **Plugins**: the four Kotlin modules, moved with as few changes as they need, JSON envelopes as they are.
- **JNI** (`src/platform/android/`): the seam's signatures on the `jni` crate, in place of `manganis`. Calls come from tokio threads:
  load classes through the activity's class loader and cache them; clear pending exceptions; survive the activity being
  recreated or gone while a recording runs. Reuse `gps/wire.rs` with its tests.
- **Resources**: icons, name, themes. The launch window's background is the theme's, light and dark, with a test in the crate that
  fails, naming the value to set, when `theme.rs` and `colors.xml` differ.
- **`build-android.sh`**: same flags and outputs as `packages/mobile/build-android.sh` (print the artifact's path last), `--target`
  included; versions from `Cargo.toml`; strips a copy and keeps the symbols; signs as before.

## Check on the emulator

Until the real screens land, prove each seam function with a temporary debug hook (not committed) or a stub screen:
location permission granted, denied, blocked; notifications; `adb emu geo fix` positions arriving through Fused and through
`LocationManager`; accelerometer samples; service and notification up while recording and still receiving fixes with the screen off;
battery exemption dialog; pick, save, share; opening a `.gpx`; fetch online and offline; rotation and dark mode while recording;
a release build; the AAB (`bundletool` if available, else inspect it); 16 KB alignment. Report library, APK and AAB sizes next to the Dioxus app's.

You will then run the end-to-end pass (09), so note your commands: boot, install, drive, screenshot, `rune inspect` over `adb forward`.
