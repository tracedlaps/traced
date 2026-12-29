# 06 Editor and track recording

Stage 3. Worktree `rune-map`, branch `rune-map` (merge `rune-app` first). Parity rows M*, A8.

## Owns

`src/screens/{editor,import,capture}.rs`, and `src/map/**`.

## Build

From `packages/ui/src/editor.rs` and `views/{editor,capture}.rs`:

- The editor: map above, sheet below, scrolling on its own. With the keyboard up, the focused field and its label stay visible
  and the map keeps its position. Editing rules are `Draft`'s; don't restate them.
- Import, new, edit, record a track, save, delete, locking while that track records; the shared tracks list updated after a save.
- Unsaved edits: do what the old app does.

Tests: draw a loop by touch, place gates, name and tag it, save, reopen, move a point, undo, delete; import each format from
`traced_core`'s test data and a broken file; a mock capture opened in the editor; the re-timing of recordings when gates move.
Scenes: every mode, a selected point, each build error, delete confirmation, locked, keyboard up (a fake inset), 360×640.
