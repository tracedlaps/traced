use dioxus::prelude::*;
use traced_core::track::{LiveStatus, Waypoint};
pub use ui::layout::{svg_point, Layout, SvgPoint};

use crate::{
    prefs::{Choice, MapView},
    recorder::RecorderCtx,
};

/// The recording's track outline and gates, with a dot at the latest fix. North up,
/// drawn in the track's own projected metres (SVG y points down, hence the flipped y).
/// Follows the dot, fading out at the edges, or shows the whole track; tapping switches.
#[component]
pub fn TrackMap() -> Element {
    let ctx = use_context::<RecorderCtx>();
    let mut view = use_context::<Signal<MapView>>();
    let toggle = move |_| {
        let next = if view() == MapView::Follow { MapView::Overview } else { MapView::Follow };
        next.save();
        view.set(next);
    };
    // Only re-derived when the track changes, not on every fix.
    let layout = use_memo(move || ctx.track.read().as_deref().map(Layout::new));
    let Some(layout) = layout() else {
        return rsx! {};
    };
    let dot = ctx
        .track
        .read()
        .as_deref()
        .zip(*ctx.fix.read())
        .map(|(track, fix)| svg_point(track, Waypoint::new(fix.longitude, fix.latitude)));
    // A replay's fixes come `speed`× as often, so the glide shortens to match.
    let glide = 1.0 / ctx.recording.read().as_ref().map_or(1.0, |r| r.clock.speed());
    let current = match ctx.live.read().as_ref().map(|l| l.status) {
        Some(LiveStatus::InProgress { sector, .. }) => Some(sector),
        _ => None,
    };

    if view() == MapView::Follow {
        // Waits at the start gate for the first fix, so the zoom doesn't jump when it comes.
        let (x, y) = dot.unwrap_or(layout.gates[0].0);
        let w = layout.follow_window();
        // Ten times as tall as wide, then sliced to the element: the scale comes from its width alone,
        // so it holds while the panels below grow and shrink the map's height.
        let (h, x, y) = (10.0 * w, -x, -y);
        let (left, top) = (-w / 2.0, -h / 2.0);
        // The track glides under a still dot, at the pace the dot would have.
        return rsx! {
            svg {
                class: "track-map follow",
                view_box: "{left} {top} {w} {h}",
                preserve_aspect_ratio: "xMidYMid slice",
                onclick: toggle,
                g {
                    style: "transform: translate({x}px, {y}px); transition-duration: {glide}s",
                    dangerous_inner_html: layout.markup(current, None),
                }
                if dot.is_some() {
                    circle { class: "you", r: w / 40.0 }
                }
            }
        };
    }

    rsx! {
        TrackSvg { layout: layout.clone(), current, onclick: toggle,
            if let Some((x, y)) = dot {
                // Positioned by transform, so CSS can glide it from one fix to the next.
                circle {
                    class: "you",
                    r: layout.dot_r,
                    style: "transform: translate({x}px, {y}px); transition-duration: {glide}s",
                }
            }
        }
    }
}

/// A track's outline, sectors (`current` highlighted) and gates; `children` draw on top,
/// in the same coordinates (see `svg_point`).
#[component]
pub fn TrackSvg(layout: Layout, current: Option<usize>, onclick: Option<EventHandler<MouseEvent>>, children: Element) -> Element {
    let [x, y, w, h] = layout.view_box;
    rsx! {
        svg { class: "track-map", view_box: "{x} {y} {w} {h}", onclick: move |e| if let Some(f) = onclick { f.call(e) },
            g { dangerous_inner_html: layout.markup(current, Some(layout.gate_half())) }
            {children}
        }
    }
}
