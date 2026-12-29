# Editor, import and capture (06)

`src/screens/{editor,import,capture}.rs`, on `map/` and `draft.rs`.

## API

```rust
editor::edit(s, draft);     // edits a `Draft` that isn't saved yet, in place of the current screen (as `Route::NewTrack`)
s.push(Route::NewTrack);    // an empty one
s.push(Route::EditTrack(id));   // a saved one: read from the store when shown, or "Track not found."
s.incoming = Some(file); s.push(Route::Import);   // imports it and opens it in the editor; `State::resume` does this

m.draw(path)                // `Map`: the path driven so far, without fitting it. It replaces `extend`: a trace is simplified
                            // again with each fix, so it isn't only added to
```

## Lines outside these files

```rust
// lib.rs's `poll`: the recorder first, so the maps are told of this frame's fix and not the last one's.
let changed = s.recorder.poll(s.units);
screens::live::poll(s);
let moved = map::poll(s, now, tx);
changed || arrived || moved

// widgets/mod.rs: `pub fn face`, its label ending in `.align(Align::Center).shrink()`, so that words wrap inside a narrow button.
// Then editor.rs's `button` is `widgets::face(p, kind, label, theme::choice(), SMALL_GAP)`: 16 px, as `.sheet button`.
```

Until then a capture's map is one fix late (`capture::tests::the_map_has_each_fix_at_once` is ignored until that line is in), the sheet's
buttons are in 17.6 px, and "Apagar ponto" leaves its button at 360 points. All three were tried on a copy of `rune-core` with these files.

## How it works

- `Ui` lives in `State`, so rotation, theme, language and text size leave the edits alone. Leaving the route drops them without asking, as
  the old editor did.
- An import or a capture *replaces* its route by `NewTrack`: back goes to where it came from. `State::enter` had reset `import::Ui` anyway.
- `built` is worked out once per draft, not per view; its `Arc` is what the map keeps its drawing by.
- Saving and deleting run off the UI thread, since the store times every recording on the track again; the buttons are off meanwhile.
- `capture::map` is the lens `map::poll` gets the map through, once per frame, and tells it what's new of the run on the way. So a fix
  rebuilds nothing.
- After Stop, "Finishing…" stays until Nominatim names the street or `platform::fetch` gives up (20 s), as before.
- Errors are kept as what happened, not as words, so they follow the language. The same now goes for the map's note.
- Something keyed and mounted with `on_mount` isn't mounted again when it's replaced between two frames by a twin with the same key: the
  page that loads `EditTrack(id)` is keyed by the id.

## Differences from the old app

- Record a track is off in the Editor tab while something is recorded or replayed: the recorder runs one thing at a time.
- A replay on a track doesn't lock its gates, only a recording does.
- With the four modes of an open track in Portuguese at 360 points, Sectors goes to a second line instead of the words leaving their buttons.
- After Stop, a capture opens in the editor in place of the recording screen, so back leads to the Editor tab.

## Slow frames after a zoom level

Left as they are. Rune's renderer already sends at most 2 MB of new images to the GPU per frame (`SHELF_UPLOAD_BUDGET_BYTES`), eight tiles,
and asks for another frame for the rest, so doing it here too would gain nothing. What remains is probably its atlas growing; not measured.

## Checks

Each through `.claude/worktrees/one`. `cargo test -p app screens::editor` (and `import`, `capture`). Snapshots: a scene shows its map only once it's laid out and its tiles are in:

```sh
LANG=pt_PT.UTF-8 target/debug/app --snap out.png --scene editor-finish --size 360x640 --theme light --at 1.5 --settle --realtime
cargo test -p app editor::tests::snaps -- --ignored   # the sheet's end, and the keyboard up, to target/snaps/editor-*.png
```

## Parity

| Row | State |
|---|---|
| M4 to M9 | done |
| M10 | done, but for the one-fix delay above; try again and Open settings only pressed or shown headless |
| M11 | the capture's map here; a replay's is on Live; History's belongs to Reports |
| A8 | the editor's part done: pending until the Editor tab shows, cold or running; not tried on a device with the real screens |
