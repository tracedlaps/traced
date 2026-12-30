//! Slippy-map maths. World coordinates are Web Mercator, 0..1 each way.

use std::f64::consts::PI;

use traced_core::track::Waypoint;

use super::tiles::Tile;

pub type World = [f64; 2];

const TILE: f64 = 256.0;
pub const MAX_ZOOM: f64 = 19.0;
/// Points drawn beyond each edge, so panning doesn't rebuild the view every frame.
const MARGIN: f32 = 160.0;

pub fn world(p: Waypoint) -> World {
    let y = p.y().to_radians();
    [p.x() / 360.0 + 0.5, 0.5 - (y.tan() + 1.0 / y.cos()).ln() / (2.0 * PI)]
}

pub fn waypoint([x, y]: World) -> Waypoint {
    Waypoint::new((x - 0.5) * 360.0, (PI * (1.0 - 2.0 * y)).sinh().atan().to_degrees())
}

pub fn lerp(a: World, b: World, t: f64) -> World {
    [0, 1].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// South-west to north-east corners around `points`.
pub fn bounds(points: impl IntoIterator<Item = World>) -> Option<[World; 2]> {
    points.into_iter().map(|p| [p, p]).reduce(|[a, b], [p, _]| [[a[0].min(p[0]), a[1].min(p[1])], [b[0].max(p[0]), b[1].max(p[1])]])
}

/// What the map shows: `center` in the middle of a `size` view, `zoom` as in tile zooms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub center: World,
    pub zoom: f64,
    pub size: [f32; 2],
    /// How much of the bottom buttons cover: `center` is in the middle of the rest.
    pub covered: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self { center: world(Waypoint::new(0.0, 30.0)), zoom: 2.0, size: [0.0; 2], covered: 0.0 }
    }
}

impl Camera {
    /// Points per world.
    fn scale(&self) -> f64 {
        TILE * self.zoom.exp2()
    }

    /// Without what's covered.
    fn free(&self) -> [f32; 2] {
        [self.size[0], self.size[1] - self.covered]
    }

    pub fn screen(&self, w: World) -> [f32; 2] {
        [0, 1].map(|i| ((w[i] - self.center[i]) * self.scale()) as f32 + self.free()[i] / 2.0)
    }

    /// Which square of a grid `side` points wide `w` is in; the grid stays put as the map pans.
    pub fn cell(&self, w: World, side: f64) -> [i64; 2] {
        w.map(|v| (v * self.scale() / side) as i64)
    }

    pub fn world(&self, p: [f32; 2]) -> World {
        [0, 1].map(|i| self.center[i] + f64::from(p[i] - self.free()[i] / 2.0) / self.scale())
    }

    pub fn pan(&mut self, d: [f32; 2]) {
        self.center = [0, 1].map(|i| (self.center[i] - f64::from(d[i]) / self.scale()).clamp(0.0, 1.0));
    }

    /// Zooms by `factor`, what's under `at` staying there.
    pub fn zoom_at(&mut self, factor: f32, at: [f32; 2]) {
        let under = self.world(at);
        self.zoom = (self.zoom + f64::from(factor.max(0.01)).log2()).clamp(2.0, MAX_ZOOM);
        let now = self.screen(under);
        self.pan([at[0] - now[0], at[1] - now[1]]);
    }

    /// Shows all of `a` to `b`, clear of the edges by `inset`: left, top, right and bottom.
    pub fn fit(&mut self, [a, b]: [World; 2], inset: [f32; 4]) {
        self.center = lerp(a, b, 0.5);
        let [l, t, r, u] = inset;
        let free = self.free();
        let free = [f64::from((free[0] - l - r).max(free[0] / 2.0)), f64::from((free[1] - t - u).max(free[1] / 2.0))];
        let zoom = |i: usize| (free[i] / (b[i] - a[i]).max(1e-9) / TILE).log2();
        self.zoom = zoom(0).min(zoom(1)).clamp(2.0, 18.0);
        self.pan([(l - r) / 2.0, (t - u) / 2.0]);
    }

    /// The offset and scale that take what's laid out for this camera to where `to` shows it.
    pub fn onto(&self, to: &Camera) -> ([f32; 2], f32) {
        (to.screen(self.world([0.0; 2])), (to.zoom - self.zoom).exp2() as f32)
    }

    /// Whether what's laid out for this camera, margin included, fills `to`'s view about as sharply.
    pub fn covers(&self, to: &Camera) -> bool {
        let (a, b) = (self.screen(to.world([0.0; 2])), self.screen(to.world(to.size)));
        self.size == to.size && (self.zoom - to.zoom).abs() <= 0.5 && self.near(a) && self.near(b)
    }

    /// Whether `p` is in view or its margin.
    pub fn near(&self, p: [f32; 2]) -> bool {
        self.crossed(p, p)
    }

    /// Whether the line from `p` to `q` may pass through the view or its margin.
    pub fn crossed(&self, p: [f32; 2], q: [f32; 2]) -> bool {
        (0..2).all(|i| p[i].max(q[i]) >= -MARGIN && p[i].min(q[i]) <= self.size[i] + MARGIN)
    }

    /// Tiles of level `z` in view and its margin, nearest the middle first.
    pub fn tiles(&self, z: u32) -> Vec<Tile> {
        let n = f64::from(z).exp2();
        let corners = [[-MARGIN; 2], self.size.map(|s| s + MARGIN)];
        let [a, b] = corners.map(|p| self.world(p).map(|v| (v * n).clamp(0.0, n - 1.0) as u32));
        let mut tiles: Vec<_> = (a[1]..=b[1]).flat_map(|y| (a[0]..=b[0]).map(move |x| (z, x, y))).collect();
        let off = |&(_, x, y): &Tile| (f64::from(x) + 0.5 - self.center[0] * n).hypot(f64::from(y) + 0.5 - self.center[1] * n);
        tiles.sort_by(|p, q| off(p).total_cmp(&off(q)));
        tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_and_camera_round_trip() {
        let p = Waypoint::new(5.975, 49.547);
        let q = waypoint(world(p));
        assert!((p.x() - q.x()).abs() < 1e-9 && (p.y() - q.y()).abs() < 1e-9);

        let mut cam = Camera { center: world(p), zoom: 16.0, size: [390.0, 500.0], covered: 100.0 };
        let base = cam;
        let (at, under) = ([100.0, 400.0], cam.world([100.0, 400.0]));
        cam.zoom_at(1.3, at);
        let now = cam.screen(under);
        assert!((now[0] - at[0]).abs() < 0.01 && (now[1] - at[1]).abs() < 0.01, "{now:?}");

        // What's laid out for the old camera lands where the new one shows it.
        let (offset, scale) = base.onto(&cam);
        let (laid, shown) = (base.screen(world(p)), cam.screen(world(p)));
        assert!((0..2).all(|i| (offset[i] + laid[i] * scale - shown[i]).abs() < 0.01));
        assert!(base.covers(&cam));
        cam.zoom_at(1.3, at);
        assert!(!base.covers(&cam), "too coarse");
    }

    #[test]
    fn fit_shows_the_bounds_inside_their_padding() {
        let mut cam = Camera { size: [412.0, 430.0], ..Camera::default() };
        let b = bounds([[0.51, 0.34], [0.511, 0.3402]]).unwrap();
        cam.fit(b, [48.0; 4]);
        let (p, q) = (cam.screen(b[0]), cam.screen(b[1]));
        assert!((p[0] - 48.0).abs() < 0.1 && (q[0] - 364.0).abs() < 0.1, "{p:?} {q:?}");
        cam.fit([b[0]; 2], [48.0; 4]);
        assert_eq!(cam.zoom, 18.0);
        (cam.size, cam.covered) = ([320.0, 227.0], 112.0);
        cam.fit(b, [48.0; 4]);
        let [y, z] = b.map(|w| cam.screen(w)[1]);
        assert!(y > 20.0 && z < 95.0, "above the buttons: {y} to {z}");
    }
}
