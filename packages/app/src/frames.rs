//! What a frame costs on each change of screen, with long tracks and many recordings.
//! `cargo test --release -p app frames -- --ignored --nocapture` prints it.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, thread, time::Duration, time::Instant};

use rune::{
    App, FrameGate, FrameObservation, StageBoundary, TouchPhase,
    tooling::{HeadlessStepper, HeadlessStepperConfig},
};

use crate::{
    draft::Draft,
    prefs::{Choice, MapView},
    screens::{
        editor,
        report::{day, drive, record},
    },
    state::{Route, State},
    test::winding,
};

type Stepper = HeadlessStepper<State>;
/// Milliseconds in each stage, what's nested in it included.
type Frame = BTreeMap<String, f64>;

const TRACKS: usize = 12;
/// Those that don't overlap; `Event` is what ran before the frame.
const STAGES: [&str; 5] = ["Event", "Runtime", "Upload", "Encode", "Submit"];

fn total(f: &Frame) -> f64 {
    STAGES.iter().filter_map(|s| f.get(*s)).sum()
}

/// `TRACKS` tracks of up to 5,000 points, and 60 recordings on them.
fn fill(s: &mut State) {
    for (k, n) in [40, 60, 90, 300, 600, 1000, 2000, 3000, 5000, 5000].into_iter().cycle().take(TRACKS - 2).enumerate() {
        s.storage.put_track(&winding(n, k)).unwrap();
    }
    s.reload();
    for i in 0..60 {
        let track = s.saved_tracks[i % TRACKS].clone();
        record(&s.storage, Some(&track), drive(&track, day(i as i64), &[0.9, 0.95 + i as f64 / 1000.0]));
    }
    s.reload();
    s.set_onboarded(true);
}

struct Bench {
    stepper: Stepper,
    frames: Rc<RefCell<Vec<Frame>>>,
}

impl Bench {
    fn new() -> Self {
        let frames = Rc::<RefCell<Vec<Frame>>>::default();
        let (seen, mut open, mut frame) = (frames.clone(), Vec::new(), Frame::new());
        let app = App::new(crate::spec()).on_frame_observation_when(FrameGate::new(true), move |o| match o {
            FrameObservation::Stage(e) if e.boundary() == StageBoundary::Begin => open.push((e.stage(), e.at())),
            FrameObservation::Stage(e) => {
                let (stage, from) = open.pop().unwrap();
                *frame.entry(format!("{stage:?}")).or_default() += (e.at() - from).as_secs_f64() * 1e3;
            }
            FrameObservation::Encoded(_) => seen.borrow_mut().push(std::mem::take(&mut frame)),
            _ => {}
        });
        // A phone's 1440 pixels across.
        let stepper = app.headless_stepper(HeadlessStepperConfig::default().size(412.0, 906.0).scale(3.5)).unwrap();
        Self { stepper, frames }
    }

    /// `n` frames at 60 Hz, in real time, as work on other threads takes.
    fn run(&mut self, n: usize, mut each: impl FnMut(&mut Stepper, usize)) {
        for i in 0..n {
            let from = Instant::now();
            each(&mut self.stepper, i);
            let event = from.elapsed().as_secs_f64() * 1e3;
            self.stepper.step_frame().unwrap();
            self.frames.borrow_mut().last_mut().unwrap().insert("Event".into(), event);
            thread::sleep(Duration::from_millis(16).saturating_sub(from.elapsed()));
        }
    }

    fn time(&mut self, what: &str, n: usize, each: impl FnMut(&mut Stepper, usize)) {
        self.frames.borrow_mut().clear();
        let rebuilds = self.stepper.runtime().stats.rebuilds;
        self.run(n, each);
        let rebuilds = self.stepper.runtime().stats.rebuilds - rebuilds;
        let instances = self.stepper.last_timings().unwrap().instance_count;
        let mut frames = self.frames.borrow_mut();
        frames.sort_by(|a, b| total(a).total_cmp(&total(b)));
        let (median, worst) = (&frames[n / 2], &frames[n - 1]);
        let slow = frames.iter().filter(|f| total(f) > 1.0).count();
        println!(
            "{what:18} median {:6.2} ms, worst {:7.2}, {slow:2} over 1 ms, {rebuilds} rebuilds, {instances:5} instances",
            total(median),
            total(worst)
        );
        let stages = ["Event", "Poll", "View", "Layout", "Text", "Paint", "GlyphAtlas", "Upload", "Encode", "Submit"];
        println!("  worst: {}", stages.map(|s| format!("{s} {:.2}", worst.get(s).unwrap_or(&0.0))).join(", "));
    }

    fn show(&mut self, to: Route) {
        self.stepper.state_mut().push(to);
        self.stepper.runtime_mut().invalidate();
    }

    /// A finger dragged across.
    fn swipe(&mut self, what: &str, dx: f32) {
        self.time(what, 50, |s, i| {
            let phase = match i {
                0 => TouchPhase::Started,
                1..15 => TouchPhase::Moved,
                15 => TouchPhase::Ended,
                _ => return,
            };
            let rt = s.runtime_mut();
            rt.touch(1, phase, 206.0 - dx / 2.0 + dx * i as f32 / 15.0, 400.0, rt.clock());
        });
    }
}

#[test]
#[ignore = "prints times"]
fn changes_of_screen() {
    let mut b = Bench::new();
    fill(b.stepper.state_mut());
    b.stepper.runtime_mut().invalidate();
    b.run(30, |_, _| {});
    for n in ["first", "again"] {
        for tab in ["History", "Tracks", "Speed"] {
            b.time(&format!("{tab}, {n}"), 40, |s, i| {
                if i == 0 {
                    s.runtime_mut().click_by_role("tab", tab);
                }
            });
        }
    }
    b.swipe("Speed to Tracks", 240.0);
    b.swipe("Tracks to History", 240.0);
    b.swipe("History to Tracks", -240.0);
    b.swipe("Tracks to Speed", -240.0);

    b.show(Route::Import);
    editor::edit(b.stepper.state_mut(), Draft::imported("New".into(), winding(5000, 11).waypoint_list().to_vec()));
    b.run(30, |_, _| {});
    b.stepper.runtime_mut().wheel(200.0, 650.0, -2000.0);
    b.run(60, |_, _| {});
    b.time("save a new track", 120, |s, i| {
        if i == 0 {
            s.runtime_mut().click_by_role("button", "Save track");
        }
    });
    assert_eq!(*b.stepper.state().route(), Route::Tracks);

    let s = b.stepper.state_mut();
    let track = s.saved_tracks.iter().max_by_key(|t| t.waypoints.len()).unwrap().clone();
    let (id, _) = record(&s.storage, Some(&track), drive(&track, day(99), &[0.9, 0.95]));
    s.recordings = s.storage.recordings();
    for (what, to) in [("a report", Route::SavedResults(id)), ("Share", Route::ShareTrack(track.uuid))] {
        b.show(to);
        b.time(what, 120, |s, i| s.runtime_mut().wheel(200.0, 400.0, if i / 20 % 2 == 0 { -12.0 } else { 12.0 }));
    }
    b.show(Route::EditTrack(track.uuid));
    b.run(30, |_, _| {});
    b.time("the map, panned", 120, |s, i| {
        let (rt, x) = (s.runtime_mut(), 20.0 + 3.0 * i as f32);
        rt.touch(1, if i == 0 { TouchPhase::Started } else { TouchPhase::Moved }, x, 250.0 + x / 3.0, rt.clock());
    });
    b.stepper.state_mut().start(Some(track));
    b.run(120, |_, _| {});
    for view in [MapView::Overview, MapView::Follow] {
        b.stepper.state_mut().choose(view);
        b.stepper.runtime_mut().invalidate();
        b.run(10, |_, _| {});
        b.time(&format!("Live, {}", view.label()), 120, |_, _| {});
    }
}
