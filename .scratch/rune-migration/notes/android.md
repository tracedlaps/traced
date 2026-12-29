# Android notes

## Not verified

- **Nothing on a real phone**: OnePlus/OPPO background killing, satellite count (the emulator reports 0), real GPS rate, `strict: true` in `check`.
- The seam was driven by a throwaway probe screen, not by Core's recorder or the real screens, which weren't merged yet.
- In a release build only launch, `register`, `take_incoming`, Back and reopening ran; the rest was exercised in debug builds (same Kotlin, nothing minified).
- The arm64 APK ran only through the emulator's translation, and the AAB not at all.
- `install_update` was followed up to Android's "unknown apps" question, not through an install.
- The service's on/off race was shown on API 37 only; for API 26 to 36, AOSP's source reads the same.
- Text size: only that the screen and its input survive a change. `min 26` devices weren't tried: the only image is Android 17 (API 37).

## Shape

- `android/`: one Gradle module, not four. The plugins are in `src/main/kotlin/dev/traced/`, package `dev.traced`, JSON as before.
- `MainActivity` hands its four plugins to Rust (`register`, in `platform/android/plugin.rs`) before Rune starts, so Rust looks up no class
  by name and needs no class loader. They live as long as the process and reach dialogs through `MainActivity.current`, so they work
  after the activity is recreated.
- The location dialog asks for fine and coarse together, as Android 12+ wants; the old app asked for fine alone. See "Approximate" below.
- `RecordingService.wanted` is the latest wish; every start of the service, late ones too, goes to the foreground and then stops itself if it's
  false. Off is one more start, never `stopService`; `stopSelf(startId)` leaves it running if it was wanted again since. The screen flag goes by `wanted` too.
- `onResume` starts the service again while something records, as Android refuses it to an app that was just left.
- `build-android.sh` prints `traced.apk` or `traced.aab`, a hard link to Gradle's file: the site links to `releases/latest/download/traced.apk`.
- `fetch` sends Traced's User-Agent (Nominatim's policy); the old Kotlin sent none.
- `tracing` goes to logcat, tag `Rune`, from INFO up.
- Versions come from `packages/app/Cargo.toml`. Gradle signs, strips, and puts the symbols in the AAB, where Play finds them.
- GitHub APKs compress the library (20 MB instead of 37); debug APKs and AABs store it, 16 KB aligned.
- `enableOnBackInvokedCallback="false"`: at the pinned revision Rune registers Android 13's back callback only for a focused field, a modal,
  `on_escape` or `on_back_gesture`, not for `on_key`. Without the attribute Android handled Back itself: it left the app from any screen, and
  finished the activity (state lost, same process) unless the launcher's icon had started it. Android calls the opt-out temporary; if a later
  target drops it, `App::on_back_gesture(|_, _, _| false)` in `lib.rs` should do the same (read, not tried).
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

## Service race

`stopService` between `startForegroundService` and the service's `startForeground` makes Android crash the app: the documentation gives a started
service a few seconds to call it, and AOSP's `ActiveServices.bringDownServiceLocked` crashes it at once if it's brought down before (read at 8.0, 12, 14 and 16).

| | Before | After |
|---|---|---|
| Editor -> Record a track, left within about 50 ms, 8 busy loops running | `ForegroundServiceDidNotStartInTimeException` at the 24th try | 96 tries: no crash |
| the same, idle phone | no crash in 324 tries | not run |
| probe: on from a thread, off from it or a frame, 0-15 ms apart | crash at the 4th | 300 idle, 300 loaded, 12 short runs: no crash |
| service, notification, wake lock after the last off | | gone each time |
| screen flag after the last off (probe, no location permission) | left on after 5 of 12 runs | off after all (with the permission) |

Start, then Home at once (one `adb shell`): the service was started before Android left the app, and comes up. With the start held up by a probe:

| Home before the service's start, by | Android | Before | After |
|---|---|---|---|
| about 2 s | allows the start, refuses `startForeground` (type location) | recording carries on without a service, for good | the same until the user returns, then the service comes up |
| about 15 s | `startForegroundService() not allowed` | the same, with a warning in logcat | the same |

The recording is journalled all along and kept: finished, or marked interrupted if Android closed the app. Without the service it gets no
promise of fixes, so it can have a gap, which nothing on screen tells. Checked again with the fix: 32 s with the screen off (63 fixes), `kill -9` while recording (service
gone, "Your last recording was cut short" on the next launch).

## "Approximate" and blocked location

- Fixed: the app never showed "blocked" nor Open settings, also after a plain "Don't allow" twice, a dead end. `Recorder::resume` reads
  `checkPermissions` after each request, and that never said blocked. It now repeats what the last request found.
- Approximate, then: "denied, needed to record", with "blocked" and Open settings. Start asks "Change to precise?" up to twice more, then only Settings
  helps; "Use precise location" there, back, Start: records.
- After the first Approximate "blocked" is early, as Start still asks: Android shows no difference (no rationale either way).

| Row | State | Shown |
|---|---|---|
| D1 | done | Dioxus debug build with a recording and settings, Rune build over it: every table identical, permissions kept, the icon pinned before opens it. Published v0.9.0 (arm64, translated) with a recording and settings, signed release over it: the same |
| D2 | done | dialogs above; `REQUEST_INSTALL_PACKAGES` in the github APK, not in the AAB |
| D3 | done | icon, monochrome icon (home screen, Icons > Minimal), name, launch window `#fafaf9`/`#0c0a09` |
| D4 | done | see `take_incoming` |
| D5 | done | debug APK, signed release APK, signed AAB (`bundletool validate`), min 26, target 36, `zipalign -P 16`, ELF segments 0x4000 |
| A4 | done | key and edge gesture: one screen back each, then to the background without finishing; reopened by icon and `am start`, same state. Debug and release |
| A10 | done, but for a recording with the real screens | rotation, dark mode, font scale, app language, Home: same screen, typed text and focus (temporary field on History) |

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
- Back closes the keyboard, then takes the focus from the field, and only then goes back a screen.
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
$adb logcat -b events -d | grep -E 'wm_(create|finish|destroy)_activity'     # was the activity finished, or only moved back
$adb emu kill
```

The image also runs arm64 APKs. A release's store can't be read (`run-as`); a scratch build with `isDebuggable = true` and the same signature,
installed over it, can. Delete it afterwards.

`-gpu host` was the first mode tried and draws; the others weren't needed. After `Always` in "Open with", clear the defaults.
