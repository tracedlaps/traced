# UI

Components the Android app (`mobile`) and the website (`web`) share:

- `map`: the Leaflet map, with place search, layers and "my location".
- `draft`: a track being edited, its gates on waypoints.
- `editor::TrackEditor`: the map editor's map and sheet; each app adds its own actions (save, export).
- `layout`: a track drawn as SVG.
- `i18n/*.ftl`: the translations, exported as `ui::EN` and `ui::PT`.

No platform dependencies here: `traced_core` comes without its `native` feature (SQLite, mock GPS),
so this builds for `wasm32-unknown-unknown` too. Styles for the map and sheet are in
`assets/map.css`, reading each app's `--bg`, `--fg`, `--muted`, `--line`, `--accent` and `--sector-*`.
