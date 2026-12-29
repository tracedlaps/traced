//! Map tiles through Rune's image cache: fetched and decoded off the UI thread, dropped from the queue once
//! nobody holds the image, and kept on disk for as long as the server's cache headers say.

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, LazyLock},
    time::Duration,
};

use rune::{
    Image, ImageCache, ImageError,
    image::{ConditionalRequest, FetchResponse, PersistentCache, PersistentCacheConfig, cache_key},
};

use super::camera::MAX_ZOOM;
use crate::{bg, platform, theme};

/// Sent with every request, as the services' usage policies ask.
pub const USER_AGENT: &str = concat!("Traced/", env!("CARGO_PKG_VERSION"), " (+https://tracedlaps.com)");

/// Zoom level, column, row.
pub type Tile = (u32, u32, u32);

/// Decoded tiles kept, those out of view included: about 350 kB each.
pub const KEEP: usize = 160;
/// Encoded tiles kept on disk.
const DISK_BYTES: u64 = 100 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Layer {
    #[default]
    Satellite,
    Streets,
}

impl Layer {
    pub fn other(self) -> Self {
        match self {
            Self::Satellite => Self::Streets,
            Self::Streets => Self::Satellite,
        }
    }

    pub fn attribution(self) -> &'static str {
        match self {
            Self::Satellite => "Tiles © Esri",
            Self::Streets => "© OpenStreetMap contributors",
        }
    }

    /// The tile level shown at `zoom`: photos one finer, for phones' dense screens, where a map's labels would shrink.
    pub fn level(self, zoom: f64) -> u32 {
        (zoom.round() + if self == Self::Satellite { 1.0 } else { 0.0 }).min(MAX_ZOOM) as u32
    }

    fn url(self, (z, x, y): Tile) -> String {
        match self {
            Self::Satellite => format!("https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}"),
            Self::Streets => format!("https://tile.openstreetmap.org/{z}/{x}/{y}.png"),
        }
    }
}

/// Gets a tile, given its layer, URL and what's on disk already.
pub type Fetch = fn(Layer, &str, ConditionalRequest) -> Result<FetchResponse, ImageError>;

pub struct Tiles {
    cache: ImageCache,
    pub fetch: Fetch,
    /// What's shown, on its way or shown lately, and the `turn` it was last wanted.
    pub held: HashMap<(Layer, Tile), (Image, u64)>,
    turn: u64,
}

impl Default for Tiles {
    fn default() -> Self {
        static DISK: LazyLock<Option<PersistentCache>> = LazyLock::new(|| disk(&platform::cache_dir()?.join("tiles"), DISK_BYTES));
        let post = bg::post();
        let cache = ImageCache::new(Arc::new(move || post.wake()));
        let (cache, fetch): (_, Fetch) = match (crate::tooling(), &*DISK) {
            (true, _) => (cache, drawn),
            (_, Some(disk)) => (cache.with_persistent_cache(disk.clone()), http),
            _ => (cache, http),
        };
        Self { cache, fetch, held: HashMap::new(), turn: 0 }
    }
}

impl Tiles {
    /// Asks for `tiles`, most wanted first, and lets go of the others: those not here yet, then the longest unused.
    pub fn want(&mut self, layer: Layer, tiles: &[Tile]) {
        self.turn += 1;
        // Rune serves the latest request first.
        for &tile in tiles.iter().rev() {
            let (cache, fetch) = (&self.cache, self.fetch);
            let request = || {
                let url = layer.url(tile);
                (cache.fetch_persistent(cache_key(&url), move |on_disk| fetch(layer, &url, on_disk)), 0)
            };
            self.held.entry((layer, tile)).or_insert_with(request).1 = self.turn;
        }
        let mut turns: Vec<_> = self.held.values().map(|(_, turn)| *turn).collect();
        turns.sort_unstable_by(|a, b| b.cmp(a));
        let oldest = turns.get(KEEP).map_or(0, |t| t + 1).min(self.turn);
        self.held.retain(|_, (image, turn)| *turn == self.turn || *turn >= oldest && image.is_ready());
    }

    pub fn get(&self, layer: Layer, tile: Tile) -> Option<&Image> {
        self.held.get(&(layer, tile)).map(|(image, _)| image)
    }

    fn failed(image: &Image) -> bool {
        // A tile the server doesn't have won't come later either.
        image.error().is_some_and(|e| !e.0.ends_with("404"))
    }

    pub fn any_failed(&self) -> bool {
        self.held.values().any(|(image, _)| Self::failed(image))
    }

    /// Lets go of what failed, for `want` to ask again.
    pub fn forget_failed(&mut self) {
        self.held.retain(|_, (image, _)| {
            let failed = Self::failed(image);
            if failed {
                self.cache.evict(image.id());
            }
            !failed
        });
    }
}

fn disk(dir: &Path, bytes: u64) -> Option<PersistentCache> {
    PersistentCache::open_dir(dir, PersistentCacheConfig::new().with_max_bytes(bytes).with_max_entries(8192)).ok()
}

pub fn http(_: Layer, url: &str, on_disk: ConditionalRequest) -> Result<FetchResponse, ImageError> {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20)));
        config.user_agent(USER_AGENT).build().into()
    });
    let mut get = AGENT.get(url);
    for (name, value) in [("If-None-Match", on_disk.etag), ("If-Modified-Since", on_disk.last_modified)] {
        if let Some(value) = value {
            get = get.header(name, &*value);
        }
    }
    let error = |e: ureq::Error| match e {
        ureq::Error::StatusCode(code) => ImageError(code.to_string()),
        e => ImageError(e.to_string()),
    };
    let mut reply = get.call().map_err(error)?;
    let header = |name| Some(reply.headers().get(name)?.to_str().ok()?.to_string());
    let (etag, last_modified, cache_control) = (header("etag"), header("last-modified"), header("cache-control"));
    if reply.status() == 304 {
        return Ok(FetchResponse::NotModified { etag, last_modified, cache_control });
    }
    let content_type = header("content-type");
    let bytes = reply.body_mut().read_to_vec().map_err(error)?.into();
    Ok(FetchResponse::Fresh { bytes, etag, last_modified, cache_control, content_type })
}

/// A drawn stand-in for tests and snapshots, which never use the network.
pub fn drawn(layer: Layer, _: &str, _: ConditionalRequest) -> Result<FetchResponse, ImageError> {
    let p = if layer == Layer::Satellite { &theme::DARK } else { &theme::LIGHT };
    let (land, road) = (&p.line.hex()[..7], &p.muted.hex()[..7]);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256"><path fill="{land}" d="M0 0h256v256H0z"/>
        <path fill="none" stroke="{road}" stroke-width="3" d="M0 128Q64 96 128 128T256 128M128 0V256"/></svg>"#
    );
    let bytes = svg.into_bytes().into();
    Ok(FetchResponse::Fresh { bytes, etag: None, last_modified: None, cache_control: None, content_type: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tile whose copy on disk is always out of date.
    fn stale(layer: Layer, url: &str, on_disk: ConditionalRequest) -> Result<FetchResponse, ImageError> {
        let mut reply = drawn(layer, url, on_disk)?;
        if let FetchResponse::Fresh { cache_control, .. } = &mut reply {
            *cache_control = Some("max-age=0".into());
        }
        Ok(reply)
    }

    #[test]
    fn tiles_on_disk_show_offline_within_their_limit() {
        let dir = std::env::temp_dir().join(format!("traced-tiles-{}", std::process::id()));
        let shown = |fetch: Fetch, bytes, x| {
            let mut tiles = Tiles { fetch, ..Tiles::default() };
            tiles.cache = tiles.cache.with_persistent_cache(disk(&dir, bytes).unwrap());
            tiles.want(Layer::Streets, &[(3, x, 0)]);
            tiles.get(Layer::Streets, (3, x, 0)).unwrap().wait().is_ok()
        };
        let offline: Fetch = |_, _, _| Err(ImageError("unreachable".into()));
        assert!(!shown(offline, DISK_BYTES, 0));
        assert!((0..4).all(|x| shown(stale, DISK_BYTES, x)));
        assert!((0..4).all(|x| shown(offline, DISK_BYTES, x)));
        assert!(shown(stale, 1000, 4), "leaves room for two");
        assert!((0..4).filter(|&x| shown(offline, 1000, x)).count() < 4);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
