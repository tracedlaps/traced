//! The track being edited: waypoints with its gates on some of them, and the edits the map makes.

use std::{collections::BTreeSet, mem};

use traced_core::track::{align, import, Track, TrackBuildError, TrackBuilder, TrackShape, Waypoint};
use uuid::Uuid;

/// What tapping does.
#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// Tapping the map adds a waypoint; tapping one selects it.
    Draw,
    /// The start gate, or a Closed track's one gate.
    Start,
    Finish,
    /// Toggles a sector gate.
    Sector,
}

/// The track being edited, its gates as indices into `waypoints`.
#[derive(Clone, Default, PartialEq)]
pub struct Draft {
    /// A saved track's; `None` until an import is first saved.
    pub uuid: Option<Uuid>,
    pub name: String,
    pub tags: Vec<String>,
    pub closed: bool,
    pub start: usize,
    /// Unused while `closed`.
    pub finish: usize,
    pub sectors: BTreeSet<usize>,
    pub waypoints: Vec<Waypoint>,
}

impl Draft {
    /// Start/finish (or a Closed track's gate) on the end waypoints, no sectors.
    pub fn imported(name: String, w: Vec<Waypoint>) -> Self {
        Self {
            name,
            closed: import::looks_closed(&w),
            finish: w.len().saturating_sub(1),
            waypoints: w,
            ..Self::default()
        }
    }

    /// The file's name and gates when it has them (a Traced export does), else guessed as `imported`.
    pub fn from_file(stem: String, track: import::Imported) -> Self {
        let name = track.name.clone().unwrap_or(stem);
        match track.builder() {
            Some(spec) => Self { uuid: None, name, ..Self::from_spec(&spec) },
            None => Self::imported(name, track.waypoints),
        }
    }

    /// Each placement on its nearest waypoint (they're normally one of them).
    pub fn from_spec(spec: &TrackBuilder) -> Self {
        let w = spec.waypoint_list();
        let at = |p: Waypoint| {
            let d = |i: &usize| (w[*i].x() - p.x()).hypot(w[*i].y() - p.y());
            (0..w.len()).min_by(|a, b| d(a).total_cmp(&d(b))).unwrap_or(0)
        };
        let (closed, start, finish) = match spec.shape() {
            TrackShape::Closed { gate } => (true, at(gate), w.len().saturating_sub(1)),
            TrackShape::Open { start, finish } => (false, at(start), at(finish)),
        };
        Self {
            uuid: Some(spec.uuid()),
            name: spec.name().into(),
            tags: spec.tag_list().to_vec(),
            closed,
            start,
            finish,
            sectors: spec.sector_placements().iter().map(|&p| at(p)).collect(),
            waypoints: w.to_vec(),
        }
    }

    /// The track as placed; `bare` keeps only gates on the end waypoints, so a bad placement still draws.
    pub fn builder(&self, bare: bool) -> TrackBuilder {
        let w = &self.waypoints;
        let (start, finish) = match bare {
            true => (0, w.len() - 1),
            false => (self.start, self.finish),
        };
        let shape = match self.closed {
            true => TrackShape::Closed { gate: w[start] },
            false => TrackShape::Open { start: w[start], finish: w[finish] },
        };
        let track = Track::builder(self.name.trim(), shape).tags(self.tags.clone()).waypoints(w.clone());
        let track = match self.uuid {
            Some(uuid) => track.with_uuid(uuid),
            None => track,
        };
        match bare {
            true => track,
            false => self.sectors.iter().fold(track, |b, &i| b.sector_gate_at(w[i])),
        }
    }

    /// The track as placed, or why it doesn't build.
    pub fn build(&self) -> Result<Track, TrackBuildError> {
        match self.waypoints.len() {
            ..2 => Err(TrackBuildError::TooFewWaypoints),
            _ => self.builder(false).build(),
        }
    }

    /// Comma-separated `tags`, trimmed and lowercased, skipping blanks and ones it has.
    pub fn add_tags(&mut self, tags: &str) {
        for t in tags.split(',').map(|t| t.trim().to_lowercase()) {
            if !t.is_empty() && !self.tags.contains(&t) {
                self.tags.push(t);
            }
        }
    }

    /// On the middle of `roads`, its gates staying on waypoints, and how far (m) those moved: typically, and at most.
    /// `None` if no road runs along it.
    pub fn aligned(&self, roads: &[Vec<Waypoint>]) -> Option<(Self, f64, f64)> {
        let mut pinned = self.sectors.clone();
        pinned.insert(self.start);
        if !self.closed {
            pinned.insert(self.finish);
        }
        let a = align::align(&self.waypoints, self.closed, &pinned, roads)?;
        let to = |i: usize| a.pinned.get(&i).copied().unwrap_or(0);
        let mut draft = Self {
            start: to(self.start),
            finish: if self.closed { a.waypoints.len() - 1 } else { to(self.finish) },
            sectors: self.sectors.iter().map(|&i| to(i)).collect(),
            waypoints: a.waypoints,
            ..self.clone()
        };
        draft.sectors.retain(|&i| i != draft.start && (draft.closed || i != draft.finish));
        Some((draft, a.typical_m, a.most_m))
    }

    /// Goes on along `line`; the first one makes the track, a loop if it comes back to its start.
    pub fn extend(&mut self, line: Vec<Waypoint>) {
        if self.waypoints.is_empty() {
            let (name, tags) = (mem::take(&mut self.name), mem::take(&mut self.tags));
            *self = Self { uuid: self.uuid, tags, ..Self::imported(name, line) };
        } else {
            line.into_iter().for_each(|w| self.insert(self.waypoints.len(), w));
        }
    }

    fn is_boundary(&self, i: usize) -> bool {
        i == self.start || !self.closed && i == self.finish
    }

    pub fn class(&self, i: usize, selected: bool) -> String {
        let class = match i {
            _ if i == self.start => "waypoint start",
            _ if !self.closed && i == self.finish => "waypoint finish",
            _ if self.sectors.contains(&i) => "waypoint gate",
            _ => "waypoint",
        };
        if selected { format!("{class} selected") } else { class.into() }
    }

    /// Adds `w` at `i`, its gates staying on their waypoints; one added right after a finish
    /// on the last waypoint takes the finish with it, so drawing a track extends it.
    pub fn insert(&mut self, i: usize, w: Waypoint) {
        let n = self.waypoints.len();
        let shift = |j: usize| if j >= i && n > 0 { j + 1 } else { j };
        self.sectors = self.sectors.iter().map(|&j| shift(j)).collect();
        self.start = shift(self.start);
        self.finish = if n > 0 && i == n && self.finish == n - 1 { n } else { shift(self.finish) };
        self.waypoints.insert(i, w);
    }

    /// Removes waypoint `i` and any sector gate on it; a start on it moves to the next
    /// waypoint, a finish to the previous one.
    pub fn remove(&mut self, i: usize) {
        self.waypoints.remove(i);
        let last = self.waypoints.len().saturating_sub(1);
        let shift = |j: usize| if j > i { j - 1 } else { j };
        self.sectors = self.sectors.iter().filter(|&&j| j != i).map(|&j| shift(j)).collect();
        self.start = shift(self.start).min(last);
        self.finish = match self.finish == i {
            true => i.saturating_sub(1),
            false => shift(self.finish),
        }
        .min(last);
        self.sectors.remove(&self.start);
        if !self.closed {
            self.sectors.remove(&self.finish);
        }
    }

    /// Moves a boundary gate onto waypoint `i` (replacing any sector gate there), or toggles one.
    /// An Open track's start moved onto (or past) its finish runs the waypoints the other way.
    pub fn place(&mut self, mode: Mode, i: usize) {
        match mode {
            Mode::Draw => return,
            Mode::Start if !self.closed && i == self.finish => (self.start, self.finish) = (i, self.start),
            Mode::Start => self.start = i,
            Mode::Finish if !self.closed && i == self.start => (self.start, self.finish) = (self.finish, i),
            Mode::Finish => self.finish = i,
            Mode::Sector if self.is_boundary(i) => return,
            Mode::Sector => {
                if !self.sectors.remove(&i) {
                    self.sectors.insert(i);
                }
                return;
            }
        }
        self.sectors.remove(&i);
        if !self.closed && self.start > self.finish {
            self.reverse();
        }
    }

    /// Runs the waypoints the other way, each gate staying on its waypoint.
    pub fn reverse(&mut self) {
        let n = self.waypoints.len().saturating_sub(1);
        self.waypoints.reverse();
        (self.start, self.finish) = (n - self.start, n - self.finish);
        self.sectors = self.sectors.iter().map(|&j| n - j).collect();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The app's presets: a karting loop and a downhill run, each with two sector gates.
    pub(crate) fn presets() -> [TrackBuilder; 2] {
        let w = import::waypoints(include_str!("../../mobile/tracks/mondercange_acl.csv")).unwrap();
        let karting = Track::builder("Mondercange ACL Karting", TrackShape::Closed { gate: w[0] })
            .tags(["karting"])
            .sector_gate_at(w[18])
            .sector_gate_at(w[32])
            .waypoints(w);
        let w = import::waypoints(include_str!("../../mobile/tracks/provisende.csv")).unwrap();
        let descent = Track::builder("Descida de Provisende", TrackShape::Open { start: w[0], finish: w[w.len() - 1] })
            .tags(["trike", "speedtrike"])
            .sector_gate_at(w[12])
            .sector_gate_at(w[27])
            .waypoints(w);
        [karting, descent]
    }

    #[test]
    fn specs_round_trip_through_a_draft() {
        for spec in presets() {
            let draft = Draft::from_spec(&spec.clone().with_uuid(Uuid::from_u128(1)));
            assert!(draft.builder(false).same_geometry(&spec), "{}", spec.name());
            assert_eq!(draft.builder(false).uuid(), Uuid::from_u128(1));
            assert_eq!(draft.builder(false).tag_list(), spec.tag_list());
        }
    }

    #[test]
    fn moving_the_start_off_the_end_shortens_the_run() {
        let [_, spec] = presets(); // Descida de Provisende, Open
        let mut draft = Draft::from_spec(&spec);
        let full = draft.builder(false).build().unwrap().sectors().map(|s| s.length).sum::<f64>();
        draft.place(Mode::Start, 1);
        let track = draft.builder(false).build().unwrap();
        assert!(track.sectors().map(|s| s.length).sum::<f64>() < full);

        // A sector gate can't sit on the start, and the start replaces one there.
        draft.place(Mode::Sector, 1);
        assert!(!draft.sectors.contains(&1));
        draft.place(Mode::Sector, 3);
        draft.place(Mode::Start, 3);
        assert!(!draft.sectors.contains(&3));
    }

    #[test]
    fn tags_are_trimmed_lowercased_and_unique() {
        let mut draft = Draft::default();
        draft.add_tags(" Karting, ,trike");
        draft.add_tags("karting,Rental ");
        assert_eq!(draft.tags, ["karting", "trike", "rental"]);
    }

    fn p(i: usize) -> Waypoint {
        Waypoint::new(6.0 + i as f64 * 0.001, 49.5)
    }

    #[test]
    fn drawing_a_track_keeps_the_finish_on_its_end() {
        let mut draft = Draft::default();
        for i in 0..3 {
            draft.insert(i, p(i));
        }
        assert_eq!((draft.start, draft.finish), (0, 2));
        assert!(draft.builder(false).build().is_ok());
    }

    #[test]
    fn aligning_keeps_the_gates_on_waypoints() {
        for spec in presets() {
            let draft = Draft::from_spec(&spec);
            // A road along it, a metre or so to the east.
            let mut road: Vec<_> = draft.waypoints.iter().map(|w| Waypoint::new(w.x() + 2e-5, w.y())).collect();
            if draft.closed {
                road.push(road[0]);
            }
            let (aligned, typical, most) = draft.aligned(&[road]).unwrap();
            assert!(typical <= most && most < 2.0, "{typical} {most}");
            assert_eq!(aligned.sectors.len(), 2);
            let (was, now) = (draft.build().unwrap(), aligned.build().unwrap());
            for (a, b) in was.sectors().zip(now.sectors()) {
                assert!((a.length - b.length).abs() < 6.0, "{} {}", a.length, b.length);
            }
            assert!(draft.aligned(&[]).is_none());
        }
    }

    #[test]
    fn lines_make_a_track_and_go_on_from_its_end() {
        let mut draft = Draft { name: "Yard".into(), ..Draft::default() };
        draft.extend((0..3).map(p).collect());
        draft.extend((3..5).map(p).collect());
        assert_eq!((draft.name.as_str(), draft.closed, draft.finish, draft.waypoints.len()), ("Yard", false, 4, 5));
        let mut round = Draft::default();
        round.extend(vec![p(0), p(1), p(2), p(0)]);
        assert!(round.closed);
    }

    #[test]
    fn placing_the_start_past_the_finish_reverses_the_waypoints() {
        let mut draft = Draft { waypoints: (0..3).map(p).collect(), finish: 2, ..Draft::default() };
        draft.place(Mode::Sector, 1);
        draft.place(Mode::Start, 2); // onto the finish: they swap
        assert_eq!(draft.waypoints, [p(2), p(1), p(0)]);
        assert_eq!((draft.start, draft.finish), (0, 2));
        assert_eq!(draft.sectors, BTreeSet::from([1]));
        assert!(draft.builder(false).build().is_ok());

        draft.place(Mode::Finish, 0); // onto the start: they swap back
        assert_eq!(draft.waypoints, [p(0), p(1), p(2)]);
        assert_eq!((draft.start, draft.finish), (0, 2));
        draft.place(Mode::Finish, 1);
        draft.place(Mode::Start, 2); // past the finish
        assert_eq!((draft.waypoints[draft.start], draft.waypoints[draft.finish]), (p(2), p(1)));
        assert!(draft.builder(false).build().is_ok());
    }

    #[test]
    fn gates_stay_on_their_waypoints_through_inserts_and_removals() {
        let mut draft = Draft { waypoints: (0..4).map(p).collect(), finish: 3, ..Draft::default() };
        draft.place(Mode::Sector, 2);
        draft.insert(1, p(9));
        assert_eq!((draft.start, draft.finish), (0, 4));
        assert_eq!(draft.sectors, BTreeSet::from([3]));

        draft.remove(3); // the sector gate's waypoint
        assert!(draft.sectors.is_empty());
        draft.place(Mode::Sector, 2);
        draft.remove(0); // the start: onto the next
        assert_eq!((draft.start, draft.finish), (0, 2));
        assert_eq!(draft.sectors, BTreeSet::from([1]));
        draft.remove(2); // the finish: onto the previous, replacing the sector gate there
        assert_eq!((draft.start, draft.finish), (0, 1));
        assert!(draft.sectors.is_empty());
        draft.remove(0);
        draft.remove(0);
        assert_eq!((draft.start, draft.finish, draft.waypoints.len()), (0, 0, 0));
    }
}
