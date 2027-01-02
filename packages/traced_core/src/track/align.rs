//! Moves a drawn track onto the middle of the road it was drawn along: the roads are followed in the order drawn, so a
//! track that passes beside itself stays on the lane it was on.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap, HashMap},
};

use geo::{Distance, Euclidean, LineString, Point, Simplify};

use super::{Projection, Waypoint, trace::EPSILON_M};

/// How far (m) a road is looked for from the drawing.
pub const REACH_M: f64 = 25.0;
/// How far apart (m) the drawing is compared with the roads.
const STEP_M: f64 = 10.0;
/// How far (m) a drawing typically is off its road.
const OFF_M: f64 = 6.0;
/// The drawing left as it is costs as much as a road this far away.
const LEAVE_M: f64 = 18.0;
/// What going between a road and the drawing costs, against jumping back and forth.
const CHANGE: f64 = 4.0;
/// Metres longer or shorter by road than drawn that cost 1.
const DETOUR_M: f64 = 4.0;
/// Roads compared at each step.
const LANES: usize = 10;

#[derive(Debug)]
pub struct Aligned {
    pub waypoints: Vec<Waypoint>,
    /// Where each of the pinned waypoints went.
    pub pinned: HashMap<usize, usize>,
    /// How far (m) the waypoints that are on a road now moved: the median, and the most.
    pub typical_m: f64,
    pub most_m: f64,
}

/// Where the drawing may be on a road: `along` metres from the start of an edge, `off` metres from the drawing.
#[derive(Clone, Copy)]
struct Spot {
    edge: usize,
    along: f64,
    at: Point,
    off: f64,
}

#[derive(Default)]
struct Roads {
    nodes: Vec<Point>,
    /// Ends and length; a way's follow each other.
    edges: Vec<(usize, usize, f64)>,
    /// Each way's edges.
    ways: Vec<std::ops::Range<usize>>,
    /// From each node, to where and how far.
    next: Vec<Vec<(usize, f64)>>,
}

impl Roads {
    /// Ways that cross share a point there, exactly.
    fn new(ways: &[Vec<Waypoint>], projection: &Projection) -> Self {
        let (mut roads, mut known) = (Self::default(), HashMap::new());
        for way in ways {
            let from = roads.edges.len();
            let nodes: Vec<_> = way
                .iter()
                .map(|&w| {
                    *known.entry((w.x().to_bits(), w.y().to_bits())).or_insert_with(|| {
                        roads.nodes.push(projection.project(w));
                        roads.next.push(Vec::new());
                        roads.nodes.len() - 1
                    })
                })
                .collect();
            for pair in nodes.windows(2).filter(|pair| pair[0] != pair[1]) {
                let (a, b) = (pair[0], pair[1]);
                let length = Euclidean.distance(roads.nodes[a], roads.nodes[b]);
                roads.edges.push((a, b, length));
                roads.next[a].push((b, length));
                roads.next[b].push((a, length));
            }
            roads.ways.push(from..roads.edges.len());
        }
        roads
    }

    fn spot(&self, edge: usize, p: Point) -> Spot {
        let (a, b, length) = self.edges[edge];
        let (a, d) = (self.nodes[a], self.nodes[b] - self.nodes[a]);
        let t = if length > 0.0 { ((p - a).dot(d) / length.powi(2)).clamp(0.0, 1.0) } else { 0.0 };
        let at = a + d * t;
        Spot { edge, along: t * length, at, off: Euclidean.distance(at, p) }
    }

    /// Wherever a way comes nearest to `p` before leaving it again: one for each time it passes.
    fn spots(&self, p: Point) -> Vec<Spot> {
        let mut spots: Vec<Spot> = Vec::new();
        for way in &self.ways {
            let near: Vec<_> = way.clone().map(|e| self.spot(e, p)).collect();
            spots.extend((0..near.len()).filter_map(|i| {
                let off = near[i].off;
                let nearest = (i == 0 || off < near[i - 1].off) && near.get(i + 1).is_none_or(|next| off <= next.off);
                (nearest && off <= REACH_M).then_some(near[i])
            }));
        }
        spots.sort_by(|a, b| a.off.total_cmp(&b.off));
        spots.truncate(LANES);
        spots
    }

    /// How far each node within `limit` is from `from` by road, and the one before it.
    fn reach(&self, from: Spot, limit: f64) -> HashMap<usize, (f64, Option<usize>)> {
        let (a, b, length) = self.edges[from.edge];
        // Millimetres, which order.
        let mm = |m: f64| (m * 1000.0) as u64;
        let mut heap = BinaryHeap::from([(Reverse(mm(from.along)), a), (Reverse(mm(length - from.along)), b)]);
        let mut found = HashMap::from([(a, (from.along, None)), (b, (length - from.along, None))]);
        while let Some((Reverse(at), node)) = heap.pop() {
            let so_far = found[&node].0;
            if at > mm(so_far) {
                continue;
            }
            for &(to, length) in &self.next[node] {
                let d = so_far + length;
                if d <= limit && found.get(&to).is_none_or(|&(was, _)| d < was) {
                    found.insert(to, (d, Some(node)));
                    heap.push((Reverse(mm(d)), to));
                }
            }
        }
        found
    }

    /// By road to `to`, given what `from` reaches: how far, and the node it's come to by, unless it's on the same edge.
    fn way_to(&self, from: Spot, reach: &HashMap<usize, (f64, Option<usize>)>, to: Spot) -> Option<(f64, Option<usize>)> {
        let (a, b, length) = self.edges[to.edge];
        let direct = (from.edge == to.edge).then(|| ((from.along - to.along).abs(), None));
        let by = |node, rest| reach.get(&node).map(|&(d, _)| (d + rest, Some(node)));
        [direct, by(a, to.along), by(b, length - to.along)].into_iter().flatten().min_by(|x, y| x.0.total_cmp(&y.0))
    }
}

/// `track` with its waypoints on the middle of `roads` where one runs along it, as few as keep its shape, and as they
/// were elsewhere. Those `pinned` keep a waypoint of their own. `None` if no road runs along any of it.
pub fn align(track: &[Waypoint], closed: bool, pinned: &BTreeSet<usize>, roads: &[Vec<Waypoint>]) -> Option<Aligned> {
    let projection = Projection::new(*track.first()?);
    let roads = Roads::new(roads, &projection);
    let drawn: Vec<_> = track.iter().map(|&w| projection.project(w)).collect();
    // The drawing every few metres, and which are its waypoints.
    let mut samples = vec![(drawn[0], Some(0))];
    let after = drawn.iter().enumerate().skip(1).map(|(i, &p)| (p, Some(i))).chain(closed.then_some((drawn[0], None)));
    for (to, i) in after {
        let from = samples[samples.len() - 1].0;
        let n = (Euclidean.distance(from, to) / STEP_M).ceil().max(1.0) as usize;
        samples.extend((1..n).map(|k| (from + (to - from) * (k as f64 / n as f64), None)));
        samples.push((to, i));
    }

    // The likeliest spot at each: the last of a sample's is none, the drawing itself.
    let spots: Vec<_> = samples.iter().map(|&(p, _)| roads.spots(p)).collect();
    let leave = (LEAVE_M / OFF_M).powi(2) / 2.0;
    let off = |s: Option<&Spot>| s.map_or(leave, |s| (s.off / OFF_M).powi(2) / 2.0);
    let limit = |step: f64| step + 2.0 * REACH_M + STEP_M;
    let mut costs: Vec<f64> = (0..=spots[0].len()).map(|k| off(spots[0].get(k))).collect();
    let mut came = Vec::with_capacity(samples.len());
    for i in 1..samples.len() {
        let step = Euclidean.distance(samples[i - 1].0, samples[i].0);
        let reach: Vec<_> = spots[i - 1].iter().map(|&s| roads.reach(s, limit(step))).collect();
        let best = (0..=spots[i].len()).map(|k| {
            let to = spots[i].get(k);
            let hops = costs.iter().enumerate().map(|(j, cost)| {
                let hop = match (spots[i - 1].get(j), to) {
                    (Some(&from), Some(&to)) => roads.way_to(from, &reach[j], to).map_or(f64::INFINITY, |(d, _)| (d - step).abs() / DETOUR_M),
                    (None, None) => 0.0,
                    _ => CHANGE,
                };
                (j, cost + hop)
            });
            let (j, cost) = hops.min_by(|a, b| a.1.total_cmp(&b.1)).expect("the drawing itself, at least");
            (j, cost + off(to))
        });
        let (from, now): (Vec<_>, Vec<_>) = best.unzip();
        came.push(from);
        costs = now;
    }
    let mut k = (0..costs.len()).min_by(|&a, &b| costs[a].total_cmp(&costs[b]))?;
    let mut chosen = vec![k];
    for from in came.iter().rev() {
        k = from[k];
        chosen.push(k);
    }
    chosen.reverse();

    // The way taken, and where in it each waypoint that must stay one is.
    let (mut path, mut kept, mut moved) = (Vec::<Point>::new(), Vec::new(), Vec::new());
    for (i, &(p, waypoint)) in samples.iter().enumerate() {
        let spot = spots[i].get(chosen[i]);
        if let Some((&from, &to)) = i.checked_sub(1).and_then(|before| spots[before].get(chosen[before])).zip(spot) {
            let reach = roads.reach(from, limit(Euclidean.distance(samples[i - 1].0, p)));
            let mut node = roads.way_to(from, &reach, to).and_then(|(_, by)| by);
            let mut nodes = Vec::new();
            while let Some(n) = node {
                nodes.push(roads.nodes[n]);
                node = reach[&n].1;
            }
            path.extend(nodes.iter().rev());
        }
        path.push(spot.map_or(p, |s| s.at));
        let Some(w) = waypoint else { continue };
        moved.extend(spot.map(|s| s.off));
        let end = !closed && (w == 0 || w == track.len() - 1);
        if spot.is_none() || end || w == 0 || pinned.contains(&w) {
            kept.push((path.len() - 1, w));
        }
    }
    if moved.is_empty() {
        return None;
    }
    moved.sort_by(f64::total_cmp);

    // As few waypoints as keep the shape between those.
    let (mut line, mut places) = (vec![path[0]], HashMap::from([(0, 0)]));
    let last = path.len() - 1;
    let stops = kept.iter().skip(1).map(|&(at, w)| (at, Some(w))).chain(closed.then_some((last, None)));
    let mut from = 0;
    for (at, w) in stops {
        let part: LineString = path[from..=at].iter().copied().collect();
        for p in part.simplify(EPSILON_M).points().skip(1) {
            if Euclidean.distance(p, line[line.len() - 1]) > 0.01 {
                line.push(p);
            }
        }
        places.extend(w.map(|w| (w, line.len() - 1)));
        from = at;
    }
    // Back at the start, or as good as.
    if closed && line.len() > 2 && Euclidean.distance(line[0], line[line.len() - 1]) < STEP_M && !places.values().any(|&i| i == line.len() - 1) {
        line.pop();
    }
    places.retain(|w, _| pinned.contains(w));
    Some(Aligned {
        waypoints: line.into_iter().map(|p| projection.unproject(p)).collect(),
        pinned: places,
        typical_m: moved[moved.len() / 2],
        most_m: moved[moved.len() - 1],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: Waypoint = Point(geo::coord! { x: 6.0, y: 49.5 });

    fn at((x, y): (f64, f64)) -> Waypoint {
        Projection::new(ORIGIN).unproject(Point::new(x, y))
    }

    fn metres(w: Waypoint) -> (f64, f64) {
        Projection::new(ORIGIN).project(w).x_y()
    }

    fn line(points: &[(f64, f64)]) -> Vec<Waypoint> {
        points.iter().copied().map(at).collect()
    }

    /// Up 200 m, across 12 and back down: two lanes nearer each other than a finger draws.
    const HAIRPIN: [(f64, f64); 4] = [(0.0, 0.0), (0.0, 200.0), (12.0, 200.0), (12.0, 0.0)];

    #[test]
    fn a_wobbly_hairpin_keeps_to_its_lanes() {
        let wobble = |i: i32| 7.0 * (f64::from(i) * 0.9).sin();
        let up = (0..=20).map(|i| (wobble(i), f64::from(i) * 10.0));
        let down = (0..=20).map(|i| (12.0 + wobble(i + 5), 200.0 - f64::from(i) * 10.0));
        let drawn: Vec<_> = up.chain(down).collect();
        let a = align(&line(&drawn), false, &BTreeSet::from([10]), &[line(&HAIRPIN)]).unwrap();
        let w: Vec<_> = a.waypoints.iter().map(|&w| metres(w)).collect();
        assert_eq!(w.len(), 5, "its corners, its ends and the one pinned: {w:?}");
        let (x, y) = w[a.pinned[&10]];
        assert!(x.abs() < 0.1 && (y - 100.0).abs() < 1.0, "{x} {y}");
        assert!(w[4].0 > 11.9 && w[4].1 < 1.0 && a.typical_m > 2.0 && a.most_m <= 7.1, "{a:?}");
    }

    #[test]
    fn a_loop_closes_and_crosses_from_way_to_way() {
        let ways = [line(&[(0.0, 0.0), (200.0, 0.0), (200.0, 100.0)]), line(&[(200.0, 100.0), (0.0, 100.0), (0.0, 0.0)])];
        let drawn = line(&[(100.0, 4.0), (196.0, -3.0), (204.0, 97.0), (4.0, 104.0), (-4.0, 3.0)]);
        let a = align(&drawn, true, &BTreeSet::from([0, 2]), &ways).unwrap();
        let w: Vec<_> = a.waypoints.iter().map(|&w| metres(w)).collect();
        assert_eq!(a.pinned.len(), 2);
        assert!((5..=6).contains(&w.len()), "{w:?}");
        for (x, y) in [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)] {
            assert!(w.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 5.0), "no {x} {y}: {w:?}");
        }
    }

    #[test]
    fn parts_with_no_road_stay_as_drawn() {
        let drawn = [(0.0, 5.0), (100.0, 5.0), (200.0, 5.0), (260.0, 80.0), (330.0, 60.0), (400.0, 90.0)];
        let a = align(&line(&drawn), false, &BTreeSet::new(), &[line(&[(-50.0, 0.0), (210.0, 0.0)])]).unwrap();
        let w: Vec<_> = a.waypoints.iter().map(|&w| metres(w)).collect();
        assert!(w[0].1.abs() < 0.1, "{w:?}");
        for &(x, y) in &drawn[3..] {
            assert!(w.iter().any(|p| (p.0 - x).hypot(p.1 - y) < 0.1), "no {x} {y}: {w:?}");
        }
        assert!(align(&line(&drawn), false, &BTreeSet::new(), &[line(&[(0.0, 500.0), (400.0, 500.0)])]).is_none());
        assert!(align(&line(&drawn), false, &BTreeSet::new(), &[]).is_none());
    }
}
