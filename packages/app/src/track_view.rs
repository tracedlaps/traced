//! A track drawn on a canvas: outline, sectors, gates and arrows.
//! A stub: the Core agent draws it, from `crate::layout::Layout`.

use std::sync::Arc;

use rune::{El, el};
use traced_core::track::Track;

use crate::theme::Palette;

/// `track` whole, sector `current` highlighted. Size it like any element.
pub fn track_view(p: &Palette, track: &Arc<Track>, _current: Option<usize>) -> El {
    el().fill(p.line).role("img").label(track.name.clone())
}
