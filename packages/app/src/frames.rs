//! What a frame costs on each change of screen, with long tracks and many recordings.
//! `cargo test --release -p app frames -- --ignored --nocapture` prints it.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc, thread, time::Duration, time::Instant};

use chrono::{DateTime, TimeDelta};
use rune::{
    App, FrameGate, FrameObservation, StageBoundary, TouchPhase,
    tooling::{HeadlessStepper, HeadlessStepperConfig},
};

use traced_core::{gps::GPSFix, track::Waypoint};
use uuid::Uuid;

use crate::{
    draft::Draft,
    prefs::{Choice, MapView},
    recorder::{Kind, Run},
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

/// The map as a finger moves it: in the editor, then under a drive being recorded, then under an hour's replay.
#[test]
#[ignore = "prints times"]
fn the_map() {
    let mut b = Bench::new();
    b.stepper.state_mut().set_onboarded(true);
    for n in [40, 300, 5000] {
        println!("{n} points:");
        b.show(Route::Import);
        b.run(5, |_, _| {});
        editor::edit(b.stepper.state_mut(), Draft::imported("New".into(), winding(n, 11).waypoint_list().to_vec()));
        b.stepper.runtime_mut().invalidate();
        b.run(60, |_, _| {});
        let held = |s: &mut Stepper, id, phase, x, y| {
            let rt = s.runtime_mut();
            rt.touch(id, phase, x, y, rt.clock());
        };
        let phase = |i| if i == 0 { TouchPhase::Started } else { TouchPhase::Moved };
        b.time("still", 30, |_, _| {});
        // Back and forth, fast.
        b.time("pan", 120, |s, i| held(s, 1, phase(i), 206.0 + 150.0 * (i as f32 / 12.0).sin(), 250.0 + i as f32 / 2.0));
        held(&mut b.stepper, 1, TouchPhase::Cancelled, 0.0, 0.0);
        let fit = |b: &mut Bench| {
            b.run(5, |_, _| {});
            b.stepper.runtime_mut().click_by_role("button", "Fit track");
            b.run(30, |_, _| {});
        };
        fit(&mut b);
        b.time("fling", 60, |s, i| match i {
            0..6 => held(s, 1, phase(i), 206.0, 250.0 + 6.0 * i as f32),
            6 => held(s, 1, TouchPhase::Ended, 206.0, 280.0),
            _ => {}
        });
        fit(&mut b);
        b.time("pinch", 120, |s, i| {
            let apart = 90.0 - 60.0 * (i as f32 / 19.0).cos();
            held(s, 1, phase(i), 206.0 - apart, 230.0);
            held(s, 2, phase(i), 206.0 + apart, 230.0);
        });
        held(&mut b.stepper, 1, TouchPhase::Cancelled, 0.0, 0.0);
        held(&mut b.stepper, 2, TouchPhase::Cancelled, 0.0, 0.0);
        fit(&mut b);
        let point = b.stepper.runtime().elements().into_iter().find(|e| e.key.as_deref() == Some("point-0")).unwrap().rect;
        let from = [point[0] + 20.0, point[1] + 20.0];
        b.time("drag a waypoint", 60, |s, i| held(s, 1, phase(i), from[0] - 60.0 * (i as f32 / 9.0).sin(), from[1]));
        b.time("and let go", 10, |s, i| {
            if i == 0 {
                held(s, 1, TouchPhase::Ended, from[0], from[1] + 30.0);
            }
        });
    }

    let road = winding(3000, 11).waypoint_list().to_vec();
    let fix = |w: &Waypoint| GPSFix { latitude: w.y(), longitude: w.x(), ..Default::default() };
    println!("a drive of 3,000 points, 10 a second:");
    b.show(Route::Import);
    b.stepper.state_mut().recorder.run = Some(Run::still(Kind::Capture, None));
    b.show(Route::RecordTrack);
    let drive = |s: &mut Stepper, i: usize| {
        if i.is_multiple_of(6) {
            let run = s.state_mut().recorder.run.as_mut().unwrap();
            let n = 2900 + i / 6;
            (run.trace, run.fix) = (road[..n].into(), Some(fix(&road[n - 1])));
        }
    };
    b.run(60, drive);
    b.time("followed", 120, |s, i| drive(s, i + 60));
    b.stepper.runtime_mut().click_by_role("button", "Fit track");
    b.run(20, |_, _| {});
    b.time("seen whole", 120, |s, i| drive(s, i + 180));

    println!("a replay of an hour, at 10x:");
    let at = |i| GPSFix { timestamp: DateTime::UNIX_EPOCH + TimeDelta::milliseconds(100 * i as i64), ..fix(&road[i % 3000]) };
    b.stepper.state_mut().recorder.run = Some(Run::still(Kind::Replay(Uuid::nil(), (0..36_000).map(at).collect()), None));
    let replay = |s: &mut Stepper, i: usize| s.state_mut().recorder.run.as_mut().unwrap().fix = Some(at(15_000 + 16 * i));
    b.show(Route::Live);
    b.run(60, replay);
    b.time("followed", 120, |s, i| replay(s, i + 60));
    b.stepper.runtime_mut().click_by_role("button", "Fit track");
    b.run(20, |_, _| {});
    b.time("seen whole", 120, |s, i| replay(s, i + 180));
}
