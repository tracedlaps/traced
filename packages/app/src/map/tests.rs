//! The map on a screen of its own: under an "Up" that steals sideways drags as the tabs do, in a page that scrolls.
//! `cargo test -p app map::tests::<name> -- --ignored --nocapture` runs what's for the eye: `snaps` renders the scenes
//! to `target/snaps/map-*.png`, `real_services` those with real tiles, `frame_times` prints them (`--profile app-release`).

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use futures::{FutureExt, channel::oneshot};
use rune::{App, AppSpec, Cx, Env, Ime, Key, Runtime, TouchPhase, WheelEvent, encode_png_rgba8, tooling::HeadlessStepperConfig};

use super::*;
use crate::{draft::Draft, prefs::Language, state::Route, test, theme::theme, tracks::PRESETS, widgets};

/// What the app's `State` will hold once screens show maps.
#[derive(Default)]
struct Demo {
    map: Map,
    view: View,
    options: Options,
    events: Vec<MapEvent>,
    /// Sideways movement the map let through.
    swiped: f32,
    left: bool,
}

thread_local!(static DEMO: *mut Demo = Box::into_raw(Box::default()));

/// This test's. Rune's handlers and views never overlap, so neither do the borrows.
fn demo<'a>() -> &'a mut Demo {
    unsafe { &mut *DEMO.with(|d| *d) }
}

fn get(_: &mut State) -> &mut Map {
    &mut demo().map
}

fn screen(s: &State, cx: &mut Cx<State>) -> El {
    crate::i18n::apply(s.language, cx.system_languages());
    let (p, d) = (theme(s, cx), demo());
    if d.left {
        return el();
    }
    let map = map(p, &d.map, &d.view, d.options, get, |_, e| demo().events.push(e));
    let page =
        widgets::scroll().child(col().h(600.0).child(map)).child(col().h(900.0).padding(16.0).child(widgets::h2(p, "Below the map")));
    col()
        .w_full()
        .h_full()
        .fill(p.bg)
        .claims_drag_axis(true)
        .touch_drag_axis(true)
        .on_drag(|_: &mut State, d, _| demo().swiped = d.dx)
        .child(page)
}

fn spec() -> AppSpec<State> {
    let poll = |s: &mut State, now, tx: &mut Tx| bg::drain(s) | poll(s, now, tx);
    AppSpec { view: screen, poll: Some(poll), scenes: SCENES, ..crate::spec() }
}

fn app() -> Runtime<State> {
    let mut rt = App::new(spec()).headless_runtime((412.0, 915.0), Env::new(true, 1.0));
    rt.check_live_only(false);
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    (0..n).for_each(|_| _ = rt.frame(1.0 / 60.0));
}

/// Frames until `done`, for tiles from other threads.
fn until(rt: &mut Runtime<State>, done: impl Fn() -> bool) {
    for _ in 0..3000 {
        rt.frame(0.05);
        if done() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("still waiting");
}

/// A finger from `from` to `to` in `steps` frames; `lift` leaves it down when false.
fn finger(rt: &mut Runtime<State>, from: [f32; 2], to: [f32; 2], steps: usize, lift: bool) {
    let mut t = rt.clock();
    rt.touch(1, TouchPhase::Started, from[0], from[1], t);
    for i in 1..=steps {
        frames(rt, 1);
        t = rt.clock();
        let k = i as f32 / steps as f32;
        rt.touch(1, TouchPhase::Moved, from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k, t);
    }
    if lift {
        rt.touch(1, TouchPhase::Ended, to[0], to[1], t);
    }
    frames(rt, 1);
}

fn tap(rt: &mut Runtime<State>, at: [f32; 2]) {
    finger(rt, at, at, 1, true);
}

/// How far the page went, under the map.
fn scrolled(rt: &Runtime<State>) -> f32 {
    -rt.elements().iter().find(|e| e.key.as_deref() == Some("map")).unwrap().rect[1]
}

/// The first preset, as the editor shows it.
fn preset() {
    let d = demo();
    let draft = Draft::from_spec(&PRESETS[0].track);
    d.view = View {
        classes: (0..draft.waypoints.len()).map(|i| draft.class(i, i == 8)).collect(),
        closed: draft.closed,
        midpoints: true,
        overlay: Some(Arc::new(draft.build().unwrap())),
        points: draft.waypoints,
    };
}

/// Two points a drag can tell apart, and the map's scale fixed around them.
fn two_points() {
    let d = demo();
    d.view.points = [[5.97, 49.547], [5.98, 49.547]].map(|[x, y]| Waypoint::new(x, y)).into();
    d.view.classes = vec!["waypoint start".into(), "waypoint finish selected".into()];
    d.view.midpoints = true;
}

fn at(i: usize) -> [f32; 2] {
    let d = demo();
    d.map.cam.screen(world(d.view.points[i]))
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.6
}

fn lap(n: usize) -> impl Iterator<Item = Waypoint> {
    PRESETS[0].track.waypoint_list().iter().copied().take(n)
}

#[test]
fn fits_on_opening_and_from_its_button() {
    preset();
    let mut rt = app();
    let fitted = demo().map.cam;
    assert!((0..demo().view.points.len()).map(at).all(|[x, y]| (47.0..=365.0).contains(&x) && (47.0..=553.0).contains(&y)));
    finger(&mut rt, [200.0, 500.0], [20.0, 300.0], 5, true);
    assert_ne!(demo().map.cam, fitted);
    rt.click_by_role("button", "Fit track");
    frames(&mut rt, 2);
    assert_eq!(demo().map.cam, fitted);
}

#[test]
fn opens_on_the_location_without_a_track() {
    let mut rt = app();
    // The stub recorder finds none.
    until(&mut rt, || demo().map.note == Some(Note::Lost));
    demo().map.fly(Waypoint::new(5.97, 49.547));
    assert_eq!(demo().map.cam.zoom, CLOSE);
}

#[test]
fn a_bare_map_still_finds_the_location_and_says_so() {
    demo().options = Options { locate: false, search: false };
    let mut rt = app();
    frames(&mut rt, 10);
    assert_eq!(demo().map.note, None, "not by itself");
    rt.click_by_role("button", "My location");
    until(&mut rt, || demo().map.note == Some(Note::Lost));
    for note in [Note::Lost, Note::Finding] {
        demo().map.note = Some(note.clone());
        rt.update(|_, _| ());
        frames(&mut rt, 2);
        rt.click_by_role("button", &note.text());
        assert_eq!(demo().map.note, None, "pressed away");
    }
}

#[test]
fn a_finger_pans_without_rebuilding_and_the_fling_stops() {
    preset();
    let mut rt = app();
    let (before, rebuilds) = (demo().map.cam, rt.stats.rebuilds);
    finger(&mut rt, [250.0, 450.0], [190.0, 390.0], 6, true);
    assert_ne!(demo().map.fling, [0.0; 2]);
    let (lifted, under) = (demo().map.cam, before.world([200.0, 200.0]));
    assert!(lifted.screen(under)[0] < 145.0);
    frames(&mut rt, 10);
    assert!(demo().map.cam.center[0] > lifted.center[0], "still moving");
    frames(&mut rt, 200);
    let rest = demo().map.cam;
    assert_eq!(demo().map.fling, [0.0; 2]);
    frames(&mut rt, 10);
    assert_eq!((demo().map.cam, rt.next_wake()), (rest, None), "and asks for no more frames");
    assert!(rt.stats.rebuilds - rebuilds <= 3, "{} rebuilds", rt.stats.rebuilds - rebuilds);
    assert_eq!((demo().swiped, scrolled(&rt), demo().events.len()), (0.0, 0.0, 0));
}

#[test]
fn a_tap_that_stops_a_fling_adds_nothing() {
    two_points();
    let mut rt = app();
    finger(&mut rt, [250.0, 450.0], [100.0, 450.0], 4, true);
    tap(&mut rt, [200.0, 450.0]);
    assert_eq!((demo().map.fling, demo().events.len()), ([0.0; 2], 0));
    let under = demo().map.cam.world([200.0, 450.0]);
    tap(&mut rt, [200.0, 450.0]);
    tap(&mut rt, [200.0, 450.0]);
    assert_eq!(demo().events, [MapEvent::TapMap(waypoint(under)); 2], "two quick taps are two points");
}

#[test]
fn two_fingers_zoom_about_themselves_and_add_nothing() {
    two_points();
    let mut rt = app();
    let before = demo().map.cam;
    let under = before.world([200.0, 400.0]);
    rt.touch(1, TouchPhase::Started, 160.0, 400.0, 0.0);
    rt.touch(2, TouchPhase::Started, 240.0, 400.0, 0.0);
    for i in 1..=10 {
        let (d, t) = (i as f32 * 8.0, f64::from(i) * 0.016);
        rt.touch(1, TouchPhase::Moved, 160.0 - d, 400.0, t);
        rt.touch(2, TouchPhase::Moved, 240.0 + d, 400.0, t);
        frames(&mut rt, 1);
    }
    rt.touch(1, TouchPhase::Ended, 80.0, 400.0, 0.2);
    rt.touch(2, TouchPhase::Ended, 320.0, 400.0, 0.2);
    frames(&mut rt, 2);
    let cam = demo().map.cam;
    assert!(cam.zoom - before.zoom > 1.0, "{} to {}", before.zoom, cam.zoom);
    assert!(close(cam.screen(under), [200.0, 400.0]), "{:?}", cam.screen(under));
    assert_eq!((demo().events.len(), demo().swiped, scrolled(&rt)), (0, 0.0, 0.0));
}

#[test]
fn a_wheel_zooms_about_the_pointer_to_19() {
    two_points();
    let mut rt = app();
    let under = demo().map.cam.world([100.0, 200.0]);
    let before = demo().map.cam.zoom;
    let notch = |rt: &mut Runtime<State>, dy| rt.wheel_event(WheelEvent::new(0.0, dy).at(100.0, 200.0).precise(false));
    notch(&mut rt, 120.0);
    frames(&mut rt, 30);
    assert!(demo().map.cam.zoom > before);
    assert!(close(demo().map.cam.screen(under), [100.0, 200.0]));
    for _ in 0..30 {
        notch(&mut rt, 400.0);
        frames(&mut rt, 2);
    }
    assert_eq!(demo().map.cam.zoom, 19.0);
}

#[test]
fn markers_tap_drag_and_insert() {
    two_points();
    let mut rt = app();
    // Zoomed out a little without laying it out again: markers keep their size and place.
    demo().map.cam.zoom_at(0.8, [200.0, 300.0]);
    frames(&mut rt, 1);
    assert_ne!(demo().map.base, demo().map.cam);
    let (cam, a, b) = (demo().map.cam, at(0), at(1));
    tap(&mut rt, b);
    assert_eq!(demo().events, [MapEvent::TapMarker(1)]);

    // Caught off its middle, it moves by what the finger does; the map stays.
    finger(&mut rt, [a[0] + 9.0, a[1]], [a[0] + 49.0, a[1] - 60.0], 5, false);
    let dot = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("point-0")).unwrap().rect;
    assert!(close([dot[0] + 20.0, dot[1] + 20.0], [a[0] + 40.0, a[1] - 60.0]), "{dot:?} from {a:?}");
    assert_eq!(dot[2].round(), TOUCH);
    assert_eq!(demo().events.len(), 1, "told once lifted");
    rt.touch(1, TouchPhase::Ended, a[0] + 49.0, a[1] - 60.0, rt.clock());
    frames(&mut rt, 1);
    let MapEvent::Drag(0, to) = demo().events[1] else { panic!("{:?}", demo().events) };
    assert!(close(cam.screen(world(to)), [a[0] + 40.0, a[1] - 60.0]));

    let middle = [(a[0] + b[0]) / 2.0, a[1]];
    finger(&mut rt, middle, [middle[0], middle[1] + 50.0], 5, true);
    let MapEvent::Insert(0, to) = demo().events[2] else { panic!("{:?}", demo().events) };
    assert!(close(cam.screen(world(to)), [middle[0], middle[1] + 50.0]));
    assert_eq!((demo().map.cam, demo().swiped, scrolled(&rt)), (cam, 0.0, 0.0));
}

#[test]
fn a_second_finger_cancels_a_markers_drag() {
    two_points();
    let mut rt = app();
    let a = at(0);
    finger(&mut rt, a, [a[0], a[1] - 60.0], 4, false);
    rt.touch(2, TouchPhase::Started, 300.0, 500.0, rt.clock());
    frames(&mut rt, 1);
    rt.touch(1, TouchPhase::Ended, a[0], a[1] - 60.0, rt.clock());
    rt.touch(2, TouchPhase::Ended, 300.0, 500.0, rt.clock());
    frames(&mut rt, 1);
    assert_eq!((demo().events.len(), demo().map.held), (0, None));
}

#[test]
fn midpoints_only_where_there_is_room() {
    two_points();
    let mut rt = app();
    let middles = |rt: &Runtime<State>| rt.elements().iter().filter(|e| e.key.as_ref().is_some_and(|k| k.starts_with("middle"))).count();
    assert_eq!(middles(&rt), 1);
    rt.update(|s, _| {
        get(s).cam.zoom -= 3.0;
        get(s).place();
    });
    frames(&mut rt, 1);
    assert_eq!(middles(&rt), 0);
}

#[test]
fn the_page_scrolls_and_the_tabs_swipe_outside_the_map() {
    two_points();
    let mut rt = app();
    finger(&mut rt, [300.0, 800.0], [150.0, 800.0], 5, true);
    assert!(demo().swiped < -100.0);
    finger(&mut rt, [300.0, 800.0], [300.0, 700.0], 5, true);
    assert!(scrolled(&rt) > 50.0);
}

#[test]
fn the_dot_glides_and_the_map_follows_until_panned() {
    demo().options.locate = false;
    let mut rt = app();
    let p: Vec<_> = lap(3).collect();
    demo().map.follow(Some(p[0]));
    frames(&mut rt, 1);
    assert_eq!((demo().map.cam.zoom, demo().map.cam.center), (CLOSE, world(p[0])));
    frames(&mut rt, 60);
    let rebuilds = rt.stats.rebuilds;
    demo().map.follow(Some(p[1]));
    frames(&mut rt, 30);
    let dot = demo().map.drive.borrow().dot.unwrap();
    let (a, b) = (world(p[0]), world(p[1]));
    let part = (dot[0] - a[0]) / (b[0] - a[0]);
    assert!((0.4..0.6).contains(&part), "half way after half the time: {part}");
    assert_eq!((demo().map.cam.center, rt.stats.rebuilds), (dot, rebuilds));

    finger(&mut rt, [300.0, 300.0], [250.0, 300.0], 4, true);
    frames(&mut rt, 200);
    let cam = demo().map.cam;
    demo().map.follow(Some(p[2]));
    frames(&mut rt, 200);
    assert_eq!((demo().map.cam, demo().map.drive.borrow().dot), (cam, Some(world(p[2]))));
    demo().map.follow(None);
    frames(&mut rt, 1);
    assert_eq!(demo().map.drive.borrow().dot, None);
}

#[test]
fn a_replay_glides_along_the_path() {
    let mut rt = app();
    demo().map.trace(lap(20));
    demo().map.replay(5);
    frames(&mut rt, 60);
    demo().map.replay(9);
    frames(&mut rt, 30);
    let drive = demo().map.drive.borrow();
    let behind = drive.behind.unwrap();
    assert!((5.5..6.5).contains(&behind), "from index 4 to 8: {behind}");
    assert_eq!(drive.dot, drive.at(behind));
}

#[test]
fn tiles_come_back_once_online() {
    static ONLINE: AtomicBool = AtomicBool::new(false);
    preset();
    demo().map.tiles.fetch = |layer, url, on_disk| match ONLINE.load(Ordering::Relaxed) {
        true => tiles::drawn(layer, url, on_disk),
        false => Err(rune::ImageError("unreachable".into())),
    };
    let mut rt = app();
    let ready = || {
        let m = &demo().map;
        m.base
            .tiles(m.layer.level(m.base.zoom))
            .iter()
            .all(|&t| m.tiles.get(m.layer, t).is_some_and(|i| i.is_ready() && i.error().is_none()))
    };
    until(&mut rt, || demo().map.tiles.any_failed());
    assert!(!ready());
    frames(&mut rt, 1);
    assert!(rt.next_wake().is_some(), "tries again by itself");
    ONLINE.store(true, Ordering::Relaxed);
    until(&mut rt, || ready() && !demo().map.tiles.any_failed());
}

#[test]
fn nothing_is_asked_for_once_the_screen_is_left() {
    preset();
    demo().map.tiles.fetch = |_, _, _| Err(rune::ImageError("unreachable".into()));
    let mut rt = app();
    until(&mut rt, || demo().map.tiles.any_failed());
    demo().left = true;
    rt.update(|_, _| {});
    frames(&mut rt, 600);
    assert_eq!(rt.next_wake(), None);
}

#[test]
fn tiles_in_memory_are_limited() {
    let mut rt = app();
    let m = &mut demo().map;
    for x in 0..100 {
        m.tiles.want(Layer::Streets, &[(12, 4 * x, 7), (12, 4 * x + 1, 7), (12, 4 * x + 2, 7)]);
        until(&mut rt, || demo().map.tiles.held.values().all(|(image, _)| image.is_ready()));
        assert!(m.tiles.held.len() <= tiles::KEEP + 3, "{}", m.tiles.held.len());
    }
    assert!(m.tiles.get(Layer::Streets, (12, 0, 7)).is_none());
    assert!(m.tiles.get(Layer::Streets, (12, 4 * 90, 7)).is_some());
}

#[test]
fn the_layer_button_names_the_other_and_credits_its_source() {
    preset();
    let mut rt = app();
    let shows = |rt: &Runtime<State>, t: &str| rt.elements().iter().any(|e| e.text.as_deref() == Some(t));
    assert!(shows(&rt, "Tiles © Esri"));
    rt.click_by_role("button", "Streets");
    frames(&mut rt, 1);
    assert!(shows(&rt, "© OpenStreetMap contributors") && shows(&rt, "Satellite"));
}

#[test]
fn a_found_place_is_flown_to() {
    let mut rt = app();
    rt.update(|s, _| get(s).found(Ok(found())));
    frames(&mut rt, 1);
    rt.click_by_role("button", "Foetz, Mondercange, Luxembourg");
    frames(&mut rt, 1);
    assert_eq!((demo().map.cam.center, demo().map.places.len()), (world(found()[1].at), 0));
    for (reply, note) in [(Ok(vec![]), Note::NoPlaces), (Err("no network".to_string()), Note::Failed("no network".into()))] {
        get(&mut rt.state).found(reply);
        assert_eq!(demo().map.note, Some(note));
    }
}

/// `reply` comes once the editor that asked was left, for another track or altogether.
fn late<T: Send + 'static>(reply: fn() -> T, done: fn(&mut Map, T)) {
    let track = Route::EditTrack(PRESETS[0].track.uuid());
    let shown = |rt: &mut Runtime<State>| {
        // Pushing it again would start it afresh.
        if *rt.state.route() != track {
            rt.update(|s, _| s.push(track));
        }
        frames(rt, 3);
        let m = &rt.state.editor.map;
        (m.cam, m.note.clone(), m.places.len())
    };
    let clean = {
        let mut rt = test::app();
        rt.state.show(Route::Tracks);
        shown(&mut rt)
    };
    for left_for in [track, Route::Tracks] {
        let mut rt = test::app();
        let (answer, answered) = oneshot::channel();
        rt.update(|s, _| {
            s.show(Route::NewTrack);
            ask(s, |s| &mut s.editor.map, answered.map(move |_| reply()), done);
            s.push(left_for);
        });
        frames(&mut rt, 3);
        answer.send(()).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        frames(&mut rt, 3);
        assert_eq!(shown(&mut rt), clean, "{left_for:?}");
    }
}

#[test]
fn a_late_reply_moves_no_other_map() {
    late(|| lap(1).next(), Map::located);
    late(|| None, Map::located);
    late(|| Ok(found()), Map::found);
}

/// The bare map on Live, at `size`.
fn replay(size: (f32, f32), language: Language) -> Runtime<State> {
    let mut rt = test::app_at(size, true);
    rt.state.language = language;
    crate::screens::live::SCENES.iter().find(|(name, _)| *name == "live-replay-untimed").unwrap().1(&mut rt.state);
    frames(&mut rt, 5);
    rt
}

#[test]
fn a_short_maps_buttons_leave_the_dot_in_view() {
    let mut rt = replay((360.0, 640.0), Language::Portuguese);
    let clear = |rt: &Runtime<State>| {
        let shown = rt.elements();
        let rect = |name: &str| shown.iter().find(|e| [&e.key, &e.label].into_iter().flatten().any(|n| n == name)).unwrap().rect;
        let ([_, top, ..], [_, dot, _, h], [_, buttons, ..]) = (rect("map"), rect("me"), rect("Ruas"));
        dot >= top && dot + h <= buttons
    };
    assert!(clear(&rt), "followed");
    rt.click_by_role("button", "Ajustar à pista");
    frames(&mut rt, 2);
    assert!(clear(&rt), "fitted");
}

fn found() -> Vec<Place> {
    let names = ["Mondercange, Esch-sur-Alzette, Luxembourg", "Foetz, Mondercange, Luxembourg"];
    names.into_iter().zip(lap(2)).map(|(n, at)| Place { name: n.into(), at }).collect()
}

/// Runs `scene` for a second, until its tiles are in, and renders it.
fn snap(name: &str, scene: &str, config: HeadlessStepperConfig, language: Language) {
    *demo() = Demo::default();
    let mut stepper = App::new(spec()).headless_stepper(config.scene(scene).scale(2.0)).unwrap();
    stepper.state_mut().language = language;
    let coming = || demo().map.tiles.held.values().any(|(image, _)| !image.is_ready());
    for i in 0.. {
        stepper.step_frame().unwrap();
        if i > 60 && !coming() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let frame = stepper.step_and_read_rgba().unwrap().0;
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/snaps");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(format!("{dir}/map-{name}.png"), encode_png_rgba8(frame.width, frame.height, &frame.bytes).unwrap()).unwrap();
}

#[test]
#[ignore = "renders the scenes to look at"]
fn snaps() {
    for (scene, _) in SCENES.iter().filter(|(name, _)| !name.starts_with("real")) {
        snap(&format!("{scene}-dark-en"), scene, HeadlessStepperConfig::default().size(412.0, 915.0).dark(true), Language::English);
        snap(&format!("{scene}-light-pt"), scene, HeadlessStepperConfig::default().size(360.0, 640.0).dark(false), Language::Portuguese);
    }
}

#[test]
#[ignore = "asks Esri, OpenStreetMap and Nominatim"]
fn real_services() {
    let mut rt = app();
    rt.click_by_role("textbox", "Search for a place");
    rt.ime(Ime::Commit("Mondercange, Luxembourg".into()));
    rt.key(Key::Enter.into());
    until(&mut rt, || !demo().map.places.is_empty());
    println!("{:?}", demo().map.places);
    bg::run(street_at(demo().map.places[0].at), |_, name| demo().map.note = name.map(Note::Failed));
    until(&mut rt, || demo().map.note.is_some());
    println!("{:?}", demo().map.note);
    for scene in ["real-satellite", "real-streets"] {
        snap(scene, scene, HeadlessStepperConfig::default().size(412.0, 915.0).dark(true), Language::English);
    }
}

#[test]
#[ignore = "prints times"]
fn frame_times() {
    for waypoints in [40, 300] {
        println!("{waypoints} waypoints, a 20-minute path at 10 Hz:");
        *demo() = Demo::default();
        time_frames(waypoints);
    }
}

fn time_frames(n: usize) {
    let mut stepper = App::new(spec()).headless_stepper(HeadlessStepperConfig::default().size(412.0, 915.0).scale(2.625)).unwrap();
    let d = demo();
    preset();
    let a = d.view.points.clone();
    let along = |i: usize, n: usize| {
        let at = i as f64 / n as f64 * a.len() as f64;
        waypoint(lerp(world(a[at as usize % a.len()]), world(a[(at as usize + 1) % a.len()]), at.fract()))
    };
    d.view.points = (0..n).map(|i| along(i, n)).collect();
    d.view.classes = vec!["waypoint".into(); n];
    d.map.trace((0..12_000).map(|i| along(i * 10 % 12_000, 12_000)));
    for _ in 0..200 {
        stepper.step_frame().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut time = |what: &str, each: &mut dyn FnMut(&mut Runtime<State>, usize)| {
        let rebuilds = stepper.runtime().stats.rebuilds;
        let mut frames: Vec<_> = (0..240)
            .map(|i| {
                let start = std::time::Instant::now();
                each(stepper.runtime_mut(), i);
                let input = start.elapsed().as_secs_f64() * 1e3;
                input + stepper.step_frame().unwrap().total_cpu_ms()
            })
            .collect();
        frames.sort_by(f64::total_cmp);
        let rebuilds = stepper.runtime().stats.rebuilds - rebuilds;
        println!(
            "{what:8} median {:5.2} ms, 99% {:5.2}, worst {:5.2}, {rebuilds} rebuilds in 240 frames",
            frames[120], frames[237], frames[239]
        );
    };
    time("still", &mut |_, _| {});
    // Fast: 1200 points a second, back and forth.
    time("pan", &mut |rt, i| {
        let x = 20.0 + 360.0 * ((i as f32 / 18.0) % 2.0 - 1.0).abs();
        rt.touch(1, if i == 0 { TouchPhase::Started } else { TouchPhase::Moved }, x, 300.0 + x / 3.0, rt.clock());
    });
    time("fling", &mut |rt, i| {
        if i == 0 {
            rt.touch(1, TouchPhase::Ended, 200.0, 300.0, rt.clock());
        }
        demo().map.fling = [900.0 * (i as f32 / 40.0).sin(), 500.0];
    });
    demo().map.fit(None);
    time("zoom", &mut |_, i| {
        let m = &mut demo().map;
        m.cam.zoom_at(if i / 60 % 2 == 0 { 1.02 } else { 1.0 / 1.02 }, [200.0, 300.0]);
    });
    demo().map.fit(None);
    time("drag", &mut |rt, i| {
        let [x, y] = at(5);
        let phase = match i {
            0 => TouchPhase::Started,
            239 => TouchPhase::Cancelled,
            _ => TouchPhase::Moved,
        };
        rt.touch(2, phase, x + (i as f32 / 9.0).sin() * 80.0, y, rt.clock());
    });
    demo().map.panned = false;
    demo().map.cam.zoom = CLOSE;
    let mut follow = |what: &str, go: fn(&mut Map, usize)| {
        demo().map.trace((0..12_000).map(|i| along(i, 12_000)));
        demo().map.cam.zoom = CLOSE;
        time(what, &mut |_, i| {
            if i % 6 == 0 {
                go(&mut demo().map, i)
            }
        });
    };
    follow("follow", |m, i| {
        let path: Vec<_> = m.drive.borrow().path.iter().copied().map(waypoint).collect();
        m.follow(Some(path[i * 10]));
        m.draw(path);
    });
    follow("replay", |m, i| m.replay(6000 + i / 6));
}

const SCENES: &[crate::scenes::Scene] = &[
    ("satellite", |_| preset()),
    ("streets", |_| {
        preset();
        demo().map.layer = Layer::Streets;
    }),
    ("capture", |_| {
        demo().options = Options { locate: false, search: false };
        demo().map.trace(lap(20));
        demo().map.follow(lap(20).last());
    }),
    ("replay", |_| {
        preset();
        demo().map.trace(lap(99));
        demo().map.panned = true;
        demo().map.replay(22);
    }),
    ("search", |_| {
        preset();
        demo().map.found(Ok(found()));
    }),
    ("real-satellite", |_| {
        preset();
        demo().map.tiles.fetch = tiles::http;
    }),
    ("real-streets", |_| {
        preset();
        demo().map.layer = Layer::Streets;
        demo().map.tiles.fetch = tiles::http;
    }),
    ("offline", |_| {
        preset();
        demo().map.tiles.fetch = |_, _, _| Err(rune::ImageError("unreachable".into()));
        demo().map.found(Err("no network".into()));
    }),
];
