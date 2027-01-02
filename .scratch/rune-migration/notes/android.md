# Android notes

## Not verified

- **Nothing on a real phone**: OnePlus/OPPO background killing, satellite count (the emulator reports 0), real GPS rate, `strict: true` in `check`.
- The arm64 APK ran only through the emulator's translation; the AAB was built and its signature checked, not installed.
- `install_update` was followed up to Android's "unknown apps" question, not through an install.
- The service's on/off race was shown on API 37 only; for API 26 to 36, AOSP's source reads the same.
- `min 26` devices weren't tried: the only image is Android 17 (API 37).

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

## Stop deadlocked Android's location service

`GpsPlugin.stop` removed the location updates, then unregistered the satellite callback. The first turns the GPS off on a thread of Android's
own, which reports a status and waits for the listeners' lock; the second holds that lock and waits for the GPS driver. Both waited for good:
the recorder never got to save, and three minutes later Android's watchdog restarted the system. Now the callback goes first.

The plugin's own `start` and `stop` in a loop, 150 to 900 ms apart (temporary code), x86_64 emulator, API 37. A hang is `dumpsys location` not
answering; the first two were checked against the watchdog's stacks.

| Source | Play Services | Order | Hangs in tries, idle | under load |
|---|---|---|---|---|
| LocationManager | off | old | 5 in 9 | 5 in 53 |
| LocationManager | off | new | 0 in 300 | 0 in 200 |
| LocationManager | on | old | 0 in 200, and 0 in 103 through Start and Stop | 0 in 150 |
| Fused | on | old | 0 in 500 | 0 in 300 |
| Fused | on | new | 0 in 500 | not run |
| Published v0.9.0, its own Start and Stop | off | old | 4 in 4 | not run |
| the same | on | old | 0 in 60 | not run |

With Play Services on neither order hung, so those rows only show that the new one does no harm there. Not covered: a real phone's GPS driver
(the emulator's may be the one that waits), and any Android version but this image.

Saving doesn't wait for the plugin's `stop` any more: `Stop` in `gps.rs` calls it on a thread of its own, holding `SESSION` until it's done. With
20 s of delay put into `stop`, Results showed and the row had its end within a second; a new start waited as "No GPS fix" with a working Stop, then
began by itself. If `stop` never returned, every later start would stay there until the app is restarted. `imu.rs` still waits: nothing showed its stop blocking.

## Frame times

Release builds on the same emulator, which only shows gross problems. Frames of 26-49 / 50-199 ms, in a run of each.

| | Rune | Dioxus |
|---|---|---|
| Replay on Live | 60 fps, p99 25 ms, CPU 16-19 %, 150 MB | 60 fps, p99 18 ms, CPU 31-36 %, 208-221 MB |
| Panning the map | p99 33 ms, 5-13 / 0, CPU 10-15 %, 119 MB | p99 19 ms, 2-3 / 0-1, CPU 15-21 %, 230 MB |
| Zooming across levels | p99 20-33 ms, 1-5 / 0-2, CPU 20 %, 146 MB | p99 86-118 ms, 45-57 / 99-109, CPU 93-114 %, 250 MB |
| Cold start | 315-396 ms | 485-511 ms |

Not quite alike: Live's map is smaller in the Dioxus app. An hour's recording (18,000 fixes, 180,000 samples, 64 laps) opens at once, and
replays at 10x and re-times without a visible stall.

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
| A10 | done | rotation, dark mode, font scale, app language, Home, also during a recording: same process, screen and typed text |

| arm64 release | Rune | Dioxus 0.9.0 |
|---|---|---|
| library, stripped | 35.1 MB | 24.0 MB |
| APK | 20 MB | 15 MB |
| AAB | 39 MB, 19 of them symbols | 15 MB |
| Play download (`bundletool get-size`) | 19.9 MB | 13.9 MB |

Debug APK (x86_64): 105 MB. Cold start of the stub app in release on the emulator: 330-390 ms.

## For Core and the screens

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
