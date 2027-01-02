# Rune migration

Specs handed to the agents porting the mobile app from Dioxus to Rune. Everyone reads `00-shared.md` and their own spec;
`parity.md` is the definition of done; `notes/` holds what each agent reports.

| Stage | Spec | Agent | Branch |
|---|---|---|---|
| 1 | `01-scaffold.md` | Sonnet 5.6, high | `rune-app` |
| 2 | `02-core.md` | Opus 5.6, high | `rune-core` |
| 2 | `03-android.md` | Opus 5.6, high | `rune-android` |
| 2 | `04-map.md` | Opus 5.6, high | `rune-map` |
| 3 | `05-live.md` | the core agent | `rune-core` |
| 3 | `06-editor.md` | the map agent | `rune-map` |
| 3 | `07-reports.md` | Sonnet 5.6, high | `rune-reports` |
| 3 | `08-settings.md` | Sonnet 5.6, high | `rune-settings` |
| 4 | `09-emulator.md` | the Android agent | `rune-app` |
| 4 | `10-review.md` | Opus 5.6, high | `rune-review` |

The branches start from a snapshot of the uncommitted shared-editor work on `main` (`f4666bc`). Once that work is committed, move the
migration onto it with `git rebase --onto main f4666bc rune-app`.
