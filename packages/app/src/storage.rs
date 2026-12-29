//! Where the app keeps its data, and the one store in it. `Storage` is a cheap handle, cloned into background work.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use chrono::{DateTime, Utc};
use traced_core::{
    gps::GPSFix,
    imu::{Alignment, ImuSample},
    recorder::{FixConsumer, RecordingSummary},
    store::{SavedRecording, Store, StoreError},
    timing::{Reference, along_lap, best_lap},
    track::{Track, TrackBuilder},
};
use tracing::warn;
use uuid::Uuid;

use crate::{
    platform,
    tracks::{PRESETS, PRESETS_VERSION},
};

/// Without a store (it couldn't be opened) the app runs on the presets and saves nothing.
#[derive(Clone, Default)]
pub struct Storage(Option<Arc<Mutex<Store>>>);

impl Storage {
    /// The app's own store, `traced.db` in the platform's data dir. Never for tests or scenes.
    /// Opened once: a second `State` in the process mustn't `recover` a recording still running.
    pub fn open() -> Self {
        static STORE: LazyLock<Storage> = LazyLock::new(|| {
            let dir = platform::data_dir().ok_or("no data dir".into());
            Storage::handle(dir.and_then(|dir| {
                fs::create_dir_all(&dir)?;
                Storage::seeded(&dir.join("traced.db"))
            }))
        });
        STORE.clone()
    }

    /// A store of its own, gone when dropped, holding the presets.
    pub fn memory() -> Self {
        Self::at(Path::new(":memory:"))
    }

    /// The store at `path`.
    pub fn at(path: &Path) -> Self {
        Self::handle(Self::seeded(path))
    }

    fn handle(store: Result<Store, Box<dyn Error>>) -> Self {
        Self(store.inspect_err(|e| warn!("store unavailable: {e}")).ok().map(|s| Arc::new(Mutex::new(s))))
    }

    /// Opens the store, seeding the presets into an empty one.
    fn seeded(path: &Path) -> Result<Store, Box<dyn Error>> {
        let store = Store::open(path)?;
        if store.tracks()?.is_empty() {
            PRESETS.iter().try_for_each(|p| store.put_track(&p.track))?;
        }
        // A preset an older release seeded takes this one's name and tags, unless its gates were moved.
        if store.setting("presets")?.as_deref() != Some(PRESETS_VERSION) {
            for p in PRESETS.iter() {
                if store.track(p.track.uuid())?.is_some_and(|t| t.same_geometry(&p.track)) {
                    store.put_track(&p.track)?;
                }
            }
            store.put_setting("presets", PRESETS_VERSION)?;
        }
        if let Err(e) = store.recover() {
            warn!("recover recordings: {e}");
        }
        Ok(store)
    }

    /// Runs `f` on the store, logging a failure as `what`. `None` without a store or on failure.
    fn with<T>(&self, what: &str, f: impl FnOnce(&mut Store) -> Result<T, StoreError>) -> Option<T> {
        let mut store = self.0.as_ref()?.lock().unwrap();
        f(&mut store).inspect_err(|e| warn!("{what}: {e}")).ok()
    }

    /// The stored tracks, or the presets alone without a store.
    pub fn tracks(&self) -> Vec<Arc<Track>> {
        let tracks = self
            .with("load tracks", |s| s.tracks())
            .unwrap_or_else(|| PRESETS.iter().filter_map(|p| p.track.clone().build().ok()).collect());
        tracks.into_iter().map(Arc::new).collect()
    }

    /// Saves `track` (new or edited). `None` if it couldn't be.
    pub fn put_track(&self, track: &TrackBuilder) -> Option<()> {
        self.with("save track", |s| s.put_track(track))
    }

    /// Saved track `id`'s spec, to edit or export.
    pub fn load_spec(&self, id: Uuid) -> Option<TrackBuilder> {
        self.with("load track", |s| s.track(id)).flatten()
    }

    /// Deletes track `id` and its recordings. `None` if it couldn't.
    pub fn delete_track(&self, id: Uuid) -> Option<()> {
        self.with("delete track", |s| s.delete_track(id))
    }

    /// Times recording `id` against `track` instead. `None` if it couldn't.
    pub fn set_recording_track(&self, id: Uuid, track: &Arc<Track>) -> Option<()> {
        self.with("change recording's track", |s| s.set_recording_track(id, track))
    }

    /// Deletes recording `id`, with its fixes and samples. `None` if it couldn't.
    pub fn delete_recording(&self, id: Uuid) -> Option<()> {
        self.with("delete recording", |s| s.delete_recording(id))
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.with("load setting", |s| s.setting(key)).flatten()
    }

    pub fn put_setting(&self, key: &str, value: &str) -> Option<()> {
        self.with("save setting", |s| s.put_setting(key, value))
    }

    /// Starts keeping a recording: its id, and the journal its `Recorder` saves fixes through.
    /// `None` without a store, when it isn't kept.
    pub fn begin(&self, started_at: DateTime<Utc>, track: Option<&Track>) -> Option<(Uuid, Box<dyn FixConsumer + Send>)> {
        let id = self.with("start recording", |s| s.begin_recording(started_at, track.map(|t| t.uuid)))?;
        Some((id, Box::new(Journal(self.clone(), id))))
    }

    /// Stores how recording `id` went (its fixes are already in), or drops it without any.
    pub fn finish(&self, id: Uuid, summary: &RecordingSummary) {
        self.with("finish recording", |s| s.finish_recording(id, summary, false));
    }

    /// How the phone sat in its mount last time, so the g-meter can start aligned.
    pub fn last_alignment(&self) -> Option<Alignment> {
        self.with("load alignment", |s| s.last_alignment()).flatten()
    }

    /// The best lap on `track` so far, to race against.
    pub fn reference(&self, track: &Track) -> Option<Reference> {
        self.with("load best lap", |s| s.reference(track)).flatten()
    }

    /// The best lap on `track` so far, each fix with its distance past the start gate; empty before any.
    pub fn best_lap_along(&self, track: &Track) -> Vec<(f64, GPSFix)> {
        self.with("load best lap", |s| {
            let recordings = s.recordings()?;
            let Some((id, lap)) = best_lap(&recordings, track.uuid) else { return Ok(Vec::new()) };
            Ok(along_lap(track, lap, &s.fixes(id)?))
        })
        .unwrap_or_default()
    }

    /// Saved recording `id`'s fixes.
    pub fn fixes(&self, id: Uuid) -> Vec<GPSFix> {
        self.with("load fixes", |s| s.fixes(id)).unwrap_or_default()
    }

    /// Saved recording `id`'s fixes and samples, to replay; `None` without any fixes.
    pub fn replay_data(&self, id: Uuid) -> Option<(Vec<GPSFix>, Vec<ImuSample>)> {
        self.with("load recording", |s| Ok((s.fixes(id)?, s.samples(id)?))).filter(|(f, _)| !f.is_empty())
    }

    /// Saved recordings, newest first.
    pub fn recordings(&self) -> Vec<SavedRecording> {
        self.with("load recordings", |s| s.recordings()).unwrap_or_default()
    }

    /// A copy of everything in `path`.
    pub fn export(&self, path: &Path) -> Option<()> {
        self.with("export", |s| s.export(path))
    }

    /// Replaces everything with the backup at `path`.
    pub fn restore(&self, path: &Path) -> Result<(), String> {
        let mut store = self.0.as_ref().ok_or("no store to restore into")?.lock().unwrap();
        store.restore(path).map_err(|e| e.to_string())
    }

    /// Exports everything to a file the user chooses; `Ok(false)` if they cancel.
    pub async fn export_backup(self) -> Result<bool, String> {
        let name = format!("traced-{}.db", chrono::Local::now().format("%Y-%m-%d"));
        let path = share_dir().ok_or("no share dir")?.join(&name);
        self.export(&path).ok_or("export failed")?;
        platform::save_file(path, name).await
    }

    /// Replaces everything with a backup the user picks; `Ok(false)` if they cancel.
    /// `State::reload` then shows it.
    pub async fn restore_backup(self) -> Result<bool, String> {
        let Some(file) = platform::pick_file().await? else { return Ok(false) };
        self.restore(&file.path).map_err(|e| format!("{}: {e}", file.name))?;
        Ok(true)
    }
}

/// Saves each fix and sample as it arrives, so a crash loses at most the one being written.
struct Journal(Storage, Uuid);

impl FixConsumer for Journal {
    fn on_fix(&mut self, fix: GPSFix) {
        self.0.with("save fix", |s| s.append_fix(self.1, &fix));
    }

    fn on_sample(&mut self, sample: ImuSample) {
        self.0.with("save IMU sample", |s| s.append_sample(self.1, &sample));
    }
}

/// An empty scratch dir to write files to share or save into. Emptied on each call, so a share
/// must get it once; on Android the only place `share_files` can share from.
pub fn share_dir() -> Option<PathBuf> {
    let dir = platform::cache_dir()?.join("share");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).inspect_err(|e| warn!("share dir: {e}")).ok()?;
    Some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_presets_and_stays_separate() {
        let (a, b) = (Storage::memory(), Storage::memory());
        assert_eq!(a.tracks().len(), PRESETS.len());
        a.delete_track(Uuid::from_u128(1)).unwrap();
        assert_eq!((a.tracks().len(), b.tracks().len()), (1, 2));
        assert_eq!(Storage::default().tracks().len(), 2);
        assert!(Storage::default().put_setting("units", "metric").is_none());
    }

    #[test]
    fn exports_and_restores() {
        let dir = std::env::temp_dir().join(format!("traced-storage-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (backup, a) = (dir.join("backup.db"), Storage::memory());
        a.put_setting("units", "imperial").unwrap();
        a.export(&backup).unwrap();
        let b = Storage::at(&dir.join("other.db"));
        b.restore(&backup).unwrap();
        assert_eq!(b.setting("units").as_deref(), Some("imperial"));
        fs::remove_dir_all(dir).unwrap();
    }
}
