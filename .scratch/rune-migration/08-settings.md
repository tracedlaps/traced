# 08 Settings, backup, updates, sharing, welcome

Stage 3. Worktree `rune-settings`, branch `rune-settings`. Parity rows S*.

## Owns

`src/screens/{settings,backup,updates,share,onboarding}.rs`.

## Build

From `views/{settings,backup,update,share,onboarding}.rs`:

- Choices apply at once, everywhere, and are saved.
- Backup, restore, share and update run through `bg`; buttons show progress and can't be pressed twice; each outcome is shown.
  After a restore: tracks, recordings and preferences reloaded.
- The share preview is the PNG that will be shared, encoded off the UI thread and redone when an option changes. Its colours come from the theme's card colours.
- Welcome: pages, dots, Skip; the safety notice; permission pages only when still needed, each asking once and moving on whatever the
  answer. Its pictures reuse the g-dial and `track_view`. Finishing it may lead to the background guide (`guide_on_start`).
- Developer section in debug Android builds only.

Tests: each choice survives a restart (temp store); export then restore into another store; restore refused while recording; the
release list from a recorded GitHub reply (no network), newest first, notes in the chosen language, none in a `play` build; the welcome
for each combination of permissions. Scenes: every page of the welcome, settings top to bottom, each update state, share with and
without a best lap, restore warning, errors.
