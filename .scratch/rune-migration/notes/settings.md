# Settings notes (settings, backup, updates, share, welcome)

## Not verified

- `cargo test -p app` has one failure in this tree: `shell`'s `the_bar_goes_back_to_live_or_to_the_update_once` (see
  "Wanted from others"; it passed with that line added).
- Nothing ran on a device or emulator, and the desktop window was never opened. So untried: the real file pickers
  (export, restore, save image, save GPX), the share sheet, the download and installer, the real permission dialogs
  from the welcome, the background guide after it, the developer switches on an Android build.
- Tests never press Export, Choose backup, Save image, Save GPX or Share: on the desktop they open a real dialog or
  write to `~/.cache/traced/share`. Their parts are tested instead (restore from a given file, the files written,
  the outcome shown).
- The update check never ran against GitHub. The release list from a reply, newest first, is `update.rs`'s own test;
  the screen is tested on a made-up list. Notes in the chosen language (`update::check`'s URL, and the re-check in
  `lib.rs`'s `poll`, which tooling skips) are untested. "Try again" is shown but never pressed: it goes to the network.
- That the welcome's last page calls `guide_on_start` is not observed: the fake phone that needs the guide is private
  to `recorder.rs`.

## Parity rows

| Row | State | Notes |
|---|---|---|
| A1 | partial | welcome done and tested; not on a device |
| A11 | partial | the picker done; a restore reloads and applies them |
| S1 | done | by touch, and read back by a new `State` |
| S2 | partial | restore tested file to store and refused while running; dialogs untried |
| S3 | done | |
| S4 | partial | every state snapped, `play` tested; real check, download and installer untried |
| S5 | partial | tested and snapped on the desktop (`settings-developer`); not on Android |
| S6 | partial | preview, best lap, file names, outcomes; share sheet and save dialogs untried |
| S7 | partial | every permission combination tested; real dialogs untried |

## Differences from the old app

- The card preview is the PNG itself; Share and Save image wait while it's redrawn.
- A restore also reloads `onboarded`, so a backup without it shows the welcome at once (old: on next launch).
- At large text on a 360x640 screen the welcome's text scrolls under the dots (the old page didn't scroll); the
  buttons stay in view.
- The restore is checked against `recorder.busy()` again after the file is chosen.
- Buttons at work are disabled; only the download says so, as before. A download stays so across leaving Settings.

## Wanted from others

- `shell.rs`, `the_bar_goes_back_to_live_or_to_the_update_once`: add `rt.invalidate();` after `rt.state.back();`.
  It passes only on the stub Settings: the view isn't rebuilt, and Settings now says "Install version 0.10.0".
- `widgets::choices`: at 360pt with 1.3x text
  "Português" spills out of its button (at 1.6x "Sistema" too). `.flex_wrap()` on the returned row doesn't help;
  `row().flex_wrap()` with growing buttons and no `min_w(0)` should.
- `Storage::restore_backup` is now unused (the screen picks, checks, then restores).
- `onboarding.rs` needs `widgets::g_dial`, the Live agent's `widgets/dial.rs`: not committed with these, and they don't
  compile without it.

## Gotchas

- A test that changes `State` directly needs `rt.invalidate()` before the next frame, or it reads the old view.
- A frame may take in `bg`'s answer: to see the screen at work, set `rt.poll = None` first, or set the flag by hand.
- `test::app()`'s `show` sets `onboarded` without saving it: `set_onboarded(true)` before exporting to restore.
- Snapshots can't wait for `bg`: the share scenes set `share::Ui::scene`, which draws the card in the view.
- The session scratchpad is shared by all agents: log into a subfolder.
