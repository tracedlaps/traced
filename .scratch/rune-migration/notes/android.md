# Android notes

## Not verified

- **Nothing on a real phone**: OnePlus/OPPO background killing, satellite count (the emulator reports 0), real GPS rate, `strict: true` in `check`.
- The seam was driven by a throwaway probe screen, not by Core's recorder or the real screens, which weren't merged yet.
- In a release build only launch, `register` and `take_incoming` ran; the rest was exercised in debug builds (same Kotlin, nothing minified).
- The arm64 APK and AAB were built and inspected, never run: the emulator is x86_64.
- The upgrade was tried debug over debug. For releases, only the certificate and `versionCode` were compared with the published v0.9.0.
- `install_update` was followed up to Android's "unknown apps" question, not through an install.
- Themed (monochrome) icon and text size weren't looked at. `min 26` devices weren't tried: the only image is Android 17 (API 37).

## Shape

- `android/`: one Gradle module, not four. The plugins are in `src/main/kotlin/dev/traced/`, package `dev.traced`, JSON as before.
- `MainActivity` hands its four plugins to Rust (`register`, in `platform/android/plugin.rs`) before Rune starts, so Rust looks up no class
  by name and needs no class loader. They live as long as the process and reach dialogs through `MainActivity.current`, so they work
  after the activity is recreated.
- The location dialog asks for fine and coarse together, as Android 12+ wants; the old app asked for fine alone.
- `fetch` sends Traced's User-Agent (Nominatim's policy); the old Kotlin sent none.
- `tracing` goes to logcat, tag `Rune`, from INFO up.
- Versions come from `packages/app/Cargo.toml`. Gradle signs, strips, and puts the symbols in the AAB, where Play finds them.
- GitHub APKs compress the library (20 MB instead of 37); debug APKs and AABs store it, 16 KB aligned.
- `platform/mod.rs` gained only tests: `wire.rs`'s, and the launch window's background against `theme.rs`.
- Dependencies added for Android: `async-stream`, `tracing-subscriber`.

## Shown on the emulator

| Seam | How |
|---|---|
| `data_dir`, `cache_dir` | `/data/user/0/com.tracedlaps.app/{files,cache}` |
| `gps`: `permission`, `request_permission` | dialog: Denied, Denied, then Blocked without a dialog; Granted after allowing it in Settings, and from the dialog |
| `gps.open_app_settings`, `location_enabled` | Traced's page opened; false/true following the system switch |
| `gps.stream(false/true)`, `status` | `geo fix` positions through Fused and LocationManager; `Searching` -> `Fixed`; `PermissionDenied` and `LocationDisabled` as errors |
| `imu.stream` | ~50 samples/s, gravity following `sensor set acceleration`; stops when dropped |
| `background.set_recording` | service (type location), notification, wake lock and screen kept on; all gone after `false` |
| same, screen off 40 s | 2 fixes/s and 50 samples/s throughout |
| same, activity gone | rotation, dark mode, relaunch (font weight), task removed from recents: same process, fixes never stopped; reopened, the screen stays on and Stop works |
| `background.request_notifications`, exemption dialog | notification dialog, then the exemption dialog on the first recording |
| `background.check` | `killed` true after `kill -9` while recording, false after a force stop |
| `pick_file`, `save_file` | file copied and read, saved with its name; `None`/`false` on back |
| `share_files` | chooser with 1 and 2 files; Traced itself received the one it shared |
| `take_incoming` | `.gpx` from Files by VIEW, cold and running, and by SEND |
| `fetch` | text online; the URL as error on a 404; `OFFLINE` in airplane mode |
| `install_update` | v0.9.0 downloaded, installer asked for permission |

| Row | State | Shown |
|---|---|---|
| D1 | done | Dioxus debug build with a recording and settings, Rune build over it: every table identical, permissions kept, the icon pinned before opens it. Release: same certificate as the published APK, `versionCode` 900 |
| D2 | done | dialogs above; `REQUEST_INSTALL_PACKAGES` in the github APK, not in the AAB |
| D3 | partial | icon, name, launch window `#fafaf9`/`#0c0a09` seen; monochrome not looked at |
| D4 | done | see `take_incoming` |
| D5 | done | debug APK, signed release APK, signed AAB (`bundletool validate`), min 26, target 36, `zipalign -P 16`, ELF segments 0x4000 |
| A4 | partial | back from the first screen leaves the app running in the background |

| arm64 release | Rune | Dioxus 0.9.0 |
|---|---|---|
| library, stripped | 35.1 MB | 24.0 MB |
| APK | 20 MB | 15 MB |
| AAB | 39 MB, 19 of them symbols | 15 MB |
| Play download (`bundletool get-size`) | 19.9 MB | 13.9 MB |

Debug APK (x86_64): 105 MB. Cold start of the stub app in release on the emulator: 330-390 ms.

## For Core and the screens

- **Status bar icons follow the system, not the theme setting**: dark app on a light system has black icons on black.
  `Tx::set_color_scheme` when the theme is chosen, and at start.
- Core's assumptions hold: `DeviceGps`, `DeviceImu` and `Background` are stateless (`Send + Sync`), one plugin per process behind them; only `request_*`
  and streams' starts wait (up to 60 s, and 5 s). After the task is removed, `start` runs again in the same process, on the same UI thread.
- While the app is in the background no frames run, so nor do `poll` and `bg::run`'s `done`.
- `request_permission` says Blocked also when the dialog is dismissed without an answer, as in the old app (from reading; not tried).

## Emulator

```sh
export ANDROID_HOME=/home/pedro/Android/Sdk ANDROID_AVD_HOME=/home/pedro/.config/.android/avd JAVA_HOME=/opt/android-studio/jbr
adb="$ANDROID_HOME/platform-tools/adb -s emulator-5580"   # in zsh, use a function
# The AVD exists: pixel_7, android-37.1 google_apis_playstore_ps16k, hw.gpu.enabled=yes, 4 GB
$ANDROID_HOME/emulator/emulator -avd traced_test -port 5580 -no-window -no-audio -no-boot-anim -no-snapshot -gpu host &   # ~40 s
$adb shell getprop sys.boot_completed                     # 1
packages/app/build-android.sh --target x86_64-linux-android | tail -1       # the APK's path; + --release
$adb install -r <apk>
$adb shell am start -n com.tracedlaps.app/dev.dioxus.main.MainActivity --es dev.rune.INSPECT_SOCKET localabstract:rune-inspect
$adb forward tcp:9222 localabstract:rune-inspect          # debug builds; only a cold start opens the socket for sure
rune inspect --socket tcp://127.0.0.1:9222 tree --compact # names and bounds in points: x 2.625 for `input tap`
$adb exec-out screencap -p > shot.png
$adb logcat -s Rune
$adb shell uiautomator dump /sdcard/u.xml                 # system dialogs; hangs or fails while something animates, so use `timeout`
$adb emu geo fix 5.98 49.5 300 9 20                       # lon lat altitude satellites knots; without knots the speed is 0
$adb emu sensor set acceleration 3:9.8:1
$adb shell cmd location set-location-enabled false
$adb shell cmd connectivity airplane-mode enable
$adb shell cmd uimode night yes
$adb shell settings put system user_rotation 1            # with accelerometer_rotation 0
$adb shell settings put secure font_weight_adjustment 300 # recreates the activity
$adb shell am stack remove <task id>                      # swiped from recents
$adb shell run-as com.tracedlaps.app kill -9 <pid>        # killed mid-recording
$adb emu kill
```

`-gpu host` was the first mode tried and draws; the others weren't needed. After `Always` in "Open with", clear the defaults.
