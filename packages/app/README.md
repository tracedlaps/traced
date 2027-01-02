# Traced, on Rune

The mobile app, ported from `packages/mobile`. From the repo root:

```sh
cargo run -p app                  # the desktop app, on the data in ~/.local/share/traced
cargo test -p app
cargo clippy -p app --all-targets
```

## Snapshots, without a window

Any `--flag` runs on an in-memory store holding the presets: the user's data and the network are left alone.

```sh
cargo run -p app -- --list-scenes
cargo run -p app -- --snap target/snaps/theme.png --scene theme --size 412x915 --scale 2 --theme dark
LANG=pt_PT.UTF-8 cargo run -p app -- --snap target/snaps/speed.png --scene speed --theme light --settle
cargo run -p app -- --tree target/snaps/tree.json --scene settings   # the element tree
```

`--text-scale 1.3` shows the large-text setting. Each screen lists its scenes in its `SCENES`.

## Change a colour

Edit `src/theme.rs`. The accent is `ACCENT`, one line for the whole app and its share card; other colours with several uses
are named beside it, the rest are in `LIGHT`, `DARK` (what it doesn't name it takes from `LIGHT`), `MAP` or `CARD`.
`--scene theme` shows the palette and every widget. No other file may name a colour; a test checks.

## Android

`build-android.sh` builds the APK and AAB. To only check that the Rust compiles for Android:

```sh
export PATH=$(echo ~/.rustup/toolchains/stable-*/bin):$PATH   # the rustup toolchain has the targets
bin=${ANDROID_NDK_HOME:-$NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin
CC_x86_64_linux_android=$bin/x86_64-linux-android26-clang AR_x86_64_linux_android=$bin/llvm-ar \
    cargo check -p app --lib --target x86_64-linux-android
```

Rune is pinned to one revision in the root `Cargo.toml`; its Kotlin host comes from that checkout.
