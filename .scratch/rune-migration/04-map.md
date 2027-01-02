# 04 Map

Stage 2, alongside Core (02) and Android (03). Worktree `rune-map`, branch `rune-map`. Parity rows M1–M4, M6, M11.

## Owns

`src/map/**`.

## Build

The slippy map as one reusable component with the contract in `00-shared.md`, starting from
`/home/pedro/dev/active/traced_rune_editor/src/{map,lib}.rs`, reaching what `packages/ui/src/map.rs` and `map.js` do:

- Tiles: Esri satellite and OSM streets, attribution per layer, fetched off the UI thread nearest first, coarser ones shown until
  they arrive, cancelled when no longer wanted, a memory cap, a disk cache in `platform::cache_dir()` that honours the servers' cache
  headers and has a size limit, an identifying User-Agent as OSM's tile policy asks (`Traced/<version> (+https://tracedlaps.com)`,
  no personal details), quiet when offline and recovering by itself.
- Gestures: pan with inertia, pinch about the fingers, wheel on the desktop; no double-tap zoom (two taps are two points). They belong
  to the map: neither the tab swipe nor the sheet's scroll may take them.
- Drawing: the track (sectors, gates, arrows) from a `Track`; points in the draft's styles (`Draft::class`), midpoint handles, a path, the
  part behind and the part ahead in a replay, the position dot gliding between fixes while the map follows until panned.
- Controls: search box with results and notes, layer toggle, my location, fit.
- `street_at(point)`, and search, through `platform::fetch`. "My location" is a function the host gives the map: Core provides the GPS's.
- Smooth: panning and gliding must not rebuild the view or re-derive geometry each frame.

Attribution stays visible on every map. Don't look for another imagery provider: the licence is an open question for Pedro.

## Tests worth having

Those of the prototype; inertia that stops; a pinch that adds no point; drag, tap, insert reported as the right `MapEvent`; fit and
follow; offline then online with a fake fetcher (tests use no network); the caches' limits.

Scenes: the preset over satellite, streets, a path being recorded, a replay half way, search results, offline. Tiles in scenes come from
the disk cache or a bundled sample, so snapshots work offline.

You will then build the editor (06) on it.
