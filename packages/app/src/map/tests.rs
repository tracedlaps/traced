//! The map on the screens that show one, mostly the editor's.
//! `cargo test -p app map::tests::<name> -- --ignored --nocapture` runs what's for the eye: `snaps` renders it to
//! `target/snaps/map-*.png`, `real_services` with real tiles, `frame_times` prints them (`--profile app-release`).

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use futures::{FutureExt, channel::oneshot};
use rune::{App, Ime, Key, Runtime, TouchPhase, WheelEvent, encode_png_rgba8, tooling::HeadlessStepperConfig};

use super::*;
use crate::{
    draft::Draft,
    prefs::Language,
    screens::{editor, live},
    state::Route,
    test,
    tracks::PRESETS,
};

fn map(rt: &mut Runtime<State>) -> &mut Map {
    &mut rt.state.editor.map
}

fn points(rt: &Runtime<State>) -> &[Waypoint] {
    &rt.state.editor.draft.waypoints
}

fn frames(rt: &mut Runtime<State>, n: usize) {
    (0..n).for_each(|_| _ = rt.frame(1.0 / 60.0));
}

/// Frames until `done`, for tiles from other threads.
fn until(rt: &mut Runtime<State>, done: impl Fn(&Map) -> bool) {
    for _ in 0..3000 {
        rt.frame(0.05);
        if done(map(rt)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("still waiting");
}

fn preset() -> Draft {
    Draft::from_spec(&PRESETS[0].track)
}

const TALL: (f32, f32) = (412.0, 915.0);
const SMALL: (f32, f32) = (360.0, 640.0);
const WIDE: (f32, f32) = (915.0, 412.0);

/// `draft` in the editor, its map `set` up before it's shown.
fn editing(draft: Draft, set: fn(&mut Map)) -> Runtime<State> {
    editing_at(TALL, draft, set)
}

fn editing_at(size: (f32, f32), draft: Draft, set: fn(&mut Map)) -> Runtime<State> {
    let mut rt = test::app_at(size, true);
    rt.check_live_only(false);
    rt.state.show(Route::Import);
    editor::edit(&mut rt.state, draft);
    set(map(&mut rt));
    frames(&mut rt, 3);
    rt
}

/// The first preset.
fn app() -> Runtime<State> {
    editing(preset(), |_| {})
}

/// Two points a drag can tell apart, across the middle.
fn two_points() -> Runtime<State> {
    editing(Draft::imported(String::new(), [5.97, 5.98].map(|x| Waypoint::new(x, 49.547)).into()), |_| {})
}

/// A new track, on a phone that's nowhere.
fn blank() -> Runtime<State> {
    let mut rt = editing(Draft::default(), |_| {});
    until(&mut rt, |m| m.note == Some(Note::Lost));
    rt
}

/// The bare map on Live, at `size`.
fn replay(size: (f32, f32), language: Language) -> Runtime<State> {
    let mut rt = test::app_at(size, true);
    rt.state.language = language;
    live::SCENES.iter().find(|(name, _)| *name == "live-replay-untimed").unwrap().1(&mut rt.state);
    frames(&mut rt, 5);
    rt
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

fn at(rt: &Runtime<State>, i: usize) -> [f32; 2] {
    rt.state.editor.map.cam.screen(world(points(rt)[i]))
}

fn box_at(rt: &Runtime<State>) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Search for a place")).unwrap().rect
}

fn close(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 0.6
}

fn shows(rt: &Runtime<State>, words: &str) -> bool {
    rt.elements().iter().any(|e| e.text.as_deref() == Some(words))
}

fn lap(n: usize) -> impl Iterator<Item = Waypoint> {
    PRESETS[0].track.waypoint_list().iter().copied().take(n)
}

fn found() -> Vec<Place> {
    let names = ["Mondercange, Esch-sur-Alzette, Luxembourg", "Foetz, Mondercange, Luxembourg"];
    names.into_iter().zip(lap(2)).map(|(n, at)| Place { name: n.into(), at }).collect()
}

/// As long as they come, and as many.
fn long() -> Vec<Place> {
    let name = |i| format!("Nürburgring Sprint course, B {i}, Nürburg, Adenau, Landkreis Ahrweiler, Rhineland-Palatinate, 53520, Germany");
    lap(5).enumerate().map(|(i, at)| Place { name: name(i), at }).collect()
}

fn offline(_: Layer, _: &str, _: rune::image::ConditionalRequest) -> Result<rune::image::FetchResponse, rune::ImageError> {
    Err(rune::ImageError("unreachable".into()))
}

#[test]
fn fits_on_opening_and_from_its_button() {
    let mut rt = app();
    let fitted = map(&mut rt).cam;
    let inside = |[x, y]: [f32; 2]| (47.0..=fitted.size[0] - 47.0).contains(&x) && (47.0..=fitted.size[1] - 47.0).contains(&y);
    assert!((0..points(&rt).len()).all(|i| inside(at(&rt, i))));
    finger(&mut rt, [200.0, 380.0], [20.0, 200.0], 5, true);
    assert_ne!(map(&mut rt).cam, fitted);
    rt.click_by_role("button", "Fit track");
    frames(&mut rt, 2);
    assert_eq!(map(&mut rt).cam, fitted);
}

#[test]
fn a_new_track_opens_on_the_location() {
    let mut rt = blank();
    let here = Waypoint::new(5.97, 49.547);
    map(&mut rt).located(Some(here));
    let m = map(&mut rt);
    assert_eq!((m.cam.center, m.cam.zoom, &m.note), (world(here), CLOSE, &None));
}

#[test]
fn a_bare_map_still_finds_the_location_and_says_so() {
    let mut rt = replay(TALL, Language::English);
    let lost = "Couldn't find your location.";
    rt.state.recorder.run.as_mut().unwrap().fix = None;
    frames(&mut rt, 10);
    assert!(!shows(&rt, lost), "not by itself");
    rt.click_by_role("button", "My location");
    std::thread::sleep(Duration::from_millis(50));
    frames(&mut rt, 3);
    assert!(shows(&rt, lost));
    rt.click_by_role("button", lost);
    frames(&mut rt, 1);
    assert!(!shows(&rt, lost), "pressed away");
}

#[test]
fn a_short_maps_buttons_leave_the_dot_in_view() {
    let mut rt = replay(SMALL, Language::Portuguese);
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

#[test]
fn a_location_nobody_asked_for_leaves_a_map_in_use_alone() {
    let mut rt = blank();
    tap(&mut rt, [200.0, 250.0]);
    let was = map(&mut rt).cam;
    for (done, moves) in [(Map::opened as fn(&mut Map, _), false), (Map::located, true)] {
        rt.update(|s, _| ask(s, |s| &mut s.editor.map, async { lap(1).next() }, done));
        std::thread::sleep(Duration::from_millis(50));
        frames(&mut rt, 3);
        assert_eq!(map(&mut rt).cam != was, moves);
    }
    // As opening does.
    let mut rt = editing(Draft::default(), |m| m.touched = true);
    until(&mut rt, |m| m.note != Some(Note::Finding));
    assert_eq!(map(&mut rt).note, None);
}

#[test]
fn a_long_list_of_places_is_reached_to_its_end() {
    for size in [TALL, WIDE] {
        let mut rt = editing_at(size, preset(), |m| m.places = long());
        frames(&mut rt, 3);
        assert_eq!(box_at(&rt)[3], box_at(&app())[3], "the list gives way, not the box");
        let last = |rt: &Runtime<State>| rt.elements().into_iter().find(|e| e.key.as_deref() == Some("place-4")).unwrap().rect;
        let ([x, y, ..], cam) = (last(&rt), map(&mut rt).cam);
        finger(&mut rt, [x + 100.0, 100.0], [x + 100.0, 100.0 - y], 8, true);
        frames(&mut rt, 120);
        assert_eq!(map(&mut rt).cam, cam, "it's the list that moves");
        let [x, y, _, h] = last(&rt);
        assert!(y + h <= cam.size[1], "{size:?}: {y}+{h} in {:?}", cam.size);
        // Where the buttons are otherwise.
        tap(&mut rt, [x + 30.0, y + h - 20.0]);
        assert_eq!(map(&mut rt).cam.center, world(long()[4].at), "{size:?}");
        frames(&mut rt, 2);
        rt.click_by_role("button", "Streets");
        assert!(map(&mut rt).layer == Layer::Streets, "they're back");
    }
}

#[test]
fn a_low_map_keeps_its_search_box_free() {
    let mut rt = editing_at(WIDE, preset(), |_| {});
    rt.update(|s, _| s.editor.name.focused = true);
    rt.set_keyboard_inset(260.0);
    frames(&mut rt, 5);
    let [x, y, _, h] = box_at(&rt);
    assert_eq!(h, box_at(&app())[3]);
    tap(&mut rt, [x + 30.0, y + h / 2.0]);
    assert!(map(&mut rt).query.focused && map(&mut rt).layer == Layer::Satellite);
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
        let m = map(rt);
        (m.cam, m.note.clone(), m.places.len())
    };
    let clean = shown(&mut app());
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

    // Nor the same one, once it was asked for something else.
    let mut rt = blank();
    let was = map(&mut rt).cam;
    rt.update(|s, _| {
        ask(s, |s| &mut s.editor.map, async { lap(1).next() }, Map::located);
        ask(s, |s| &mut s.editor.map, async { Ok(found()) }, Map::found);
    });
    until(&mut rt, |m| !m.places.is_empty());
    frames(&mut rt, 3);
    assert_eq!(map(&mut rt).cam, was);
}

#[test]
fn a_finger_pans_without_rebuilding_and_the_fling_stops() {
    let mut rt = app();
    let (before, rebuilds) = (map(&mut rt).cam, rt.stats.rebuilds);
    finger(&mut rt, [250.0, 380.0], [190.0, 320.0], 6, true);
    assert_ne!(map(&mut rt).fling, [0.0; 2]);
    let (lifted, under) = (map(&mut rt).cam, before.world([200.0, 200.0]));
    assert!(lifted.screen(under)[0] < 145.0);
    frames(&mut rt, 10);
    assert!(map(&mut rt).cam.center[0] > lifted.center[0], "still moving");
    frames(&mut rt, 200);
    let rest = map(&mut rt).cam;
    assert_eq!(map(&mut rt).fling, [0.0; 2]);
    frames(&mut rt, 10);
    assert_eq!((map(&mut rt).cam, rt.next_wake()), (rest, None), "and asks for no more frames");
    assert!(rt.stats.rebuilds - rebuilds <= 3, "{} rebuilds", rt.stats.rebuilds - rebuilds);
    assert!(points(&rt) == preset().waypoints);
}

#[test]
fn a_tap_that_stops_a_fling_adds_nothing() {
    let mut rt = two_points();
    finger(&mut rt, [250.0, 350.0], [100.0, 350.0], 4, true);
    tap(&mut rt, [250.0, 350.0]);
    assert_eq!((map(&mut rt).fling, points(&rt).len()), ([0.0; 2], 2));
    let taps = [[250.0, 350.0], [330.0, 330.0]];
    taps.into_iter().for_each(|at| tap(&mut rt, at));
    assert_eq!(points(&rt).len(), 4, "two quick taps are two points");
    assert!(close(at(&rt, 2), taps[0]) && close(at(&rt, 3), taps[1]));
}

#[test]
fn two_fingers_zoom_about_themselves_and_add_nothing() {
    let mut rt = two_points();
    let before = map(&mut rt).cam;
    let under = before.world([200.0, 350.0]);
    rt.touch(1, TouchPhase::Started, 160.0, 350.0, 0.0);
    rt.touch(2, TouchPhase::Started, 240.0, 350.0, 0.0);
    for i in 1..=10 {
        let (d, t) = (i as f32 * 8.0, f64::from(i) * 0.016);
        rt.touch(1, TouchPhase::Moved, 160.0 - d, 350.0, t);
        rt.touch(2, TouchPhase::Moved, 240.0 + d, 350.0, t);
        frames(&mut rt, 1);
    }
    rt.touch(1, TouchPhase::Ended, 80.0, 350.0, 0.2);
    rt.touch(2, TouchPhase::Ended, 320.0, 350.0, 0.2);
    frames(&mut rt, 2);
    let cam = map(&mut rt).cam;
    assert!(cam.zoom - before.zoom > 1.0, "{} to {}", before.zoom, cam.zoom);
    assert!(close(cam.screen(under), [200.0, 350.0]), "{:?}", cam.screen(under));
    assert_eq!(points(&rt).len(), 2);
}

#[test]
fn a_wheel_zooms_about_the_pointer_to_19() {
    let mut rt = two_points();
    let before = map(&mut rt).cam;
    let under = before.world([100.0, 150.0]);
    let notch = |rt: &mut Runtime<State>, dy| rt.wheel_event(WheelEvent::new(0.0, dy).at(100.0, 150.0).precise(false));
    notch(&mut rt, 120.0);
    frames(&mut rt, 30);
    assert!(map(&mut rt).cam.zoom > before.zoom);
    assert!(close(map(&mut rt).cam.screen(under), [100.0, 150.0]));
    for _ in 0..30 {
        notch(&mut rt, 400.0);
        frames(&mut rt, 2);
    }
    assert_eq!(map(&mut rt).cam.zoom, 19.0);
}

#[test]
fn markers_tap_drag_and_insert() {
    let mut rt = two_points();
    // Zoomed out a little without laying it out again: markers keep their size and place.
    map(&mut rt).cam.zoom_at(0.8, [200.0, 235.0]);
    frames(&mut rt, 1);
    let (Map { base, cam, .. }, a, b) = (&rt.state.editor.map, at(&rt, 0), at(&rt, 1));
    let cam = *cam;
    assert_ne!(*base, cam);
    tap(&mut rt, b);
    assert_eq!(rt.state.editor.selected, Some(1));

    // Caught off its middle, it moves by what the finger does; the map stays.
    let was = points(&rt)[0];
    finger(&mut rt, [a[0] + 9.0, a[1]], [a[0] + 49.0, a[1] - 60.0], 5, false);
    let dot = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("point-0")).unwrap().rect;
    let to = [a[0] + 40.0, a[1] - 60.0];
    assert!(close([dot[0] + 20.0, dot[1] + 20.0], to), "{dot:?} from {a:?}");
    assert_eq!(dot[2].round(), TOUCH);
    assert!(points(&rt)[0] == was, "told once lifted");
    rt.touch(1, TouchPhase::Ended, a[0] + 49.0, a[1] - 60.0, rt.clock());
    frames(&mut rt, 1);
    assert!(close(at(&rt, 0), to));

    let [x, y] = [0, 1].map(|i| (to[i] + b[i]) / 2.0);
    finger(&mut rt, [x, y], [x, y + 50.0], 5, true);
    assert_eq!(points(&rt).len(), 3);
    assert!(close(at(&rt, 1), [x, y + 50.0]));
    assert_eq!(map(&mut rt).cam, cam);
}

#[test]
fn a_second_finger_cancels_a_markers_drag() {
    let mut rt = two_points();
    let (was, a) = (points(&rt).to_vec(), at(&rt, 0));
    finger(&mut rt, a, [a[0], a[1] - 60.0], 4, false);
    rt.touch(2, TouchPhase::Started, 300.0, 380.0, rt.clock());
    frames(&mut rt, 1);
    rt.touch(1, TouchPhase::Ended, a[0], a[1] - 60.0, rt.clock());
    rt.touch(2, TouchPhase::Ended, 300.0, 380.0, rt.clock());
    frames(&mut rt, 1);
    assert!(points(&rt) == was && map(&mut rt).held.is_none());
}

#[test]
fn midpoints_only_where_there_is_room() {
    let mut rt = two_points();
    let middles = |rt: &Runtime<State>| rt.elements().iter().filter(|e| e.key.as_ref().is_some_and(|k| k.starts_with("middle"))).count();
    assert_eq!(middles(&rt), 1);
    rt.update(|s, _| {
        s.editor.map.cam.zoom -= 3.0;
        s.editor.map.place();
    });
    frames(&mut rt, 1);
    assert_eq!(middles(&rt), 0);
}

#[test]
fn the_dot_glides_and_the_map_follows_until_panned() {
    let mut rt = blank();
    let p: Vec<_> = lap(3).collect();
    map(&mut rt).follow(Some(p[0]));
    frames(&mut rt, 1);
    assert_eq!((map(&mut rt).cam.zoom, map(&mut rt).cam.center), (CLOSE, world(p[0])));
    frames(&mut rt, 60);
    let rebuilds = rt.stats.rebuilds;
    map(&mut rt).follow(Some(p[1]));
    frames(&mut rt, 30);
    let dot = map(&mut rt).drive.borrow().dot.unwrap();
    let (a, b) = (world(p[0]), world(p[1]));
    let part = (dot[0] - a[0]) / (b[0] - a[0]);
    assert!((0.4..0.6).contains(&part), "half way after half the time: {part}");
    assert_eq!((map(&mut rt).cam.center, rt.stats.rebuilds), (dot, rebuilds));

    finger(&mut rt, [300.0, 300.0], [250.0, 300.0], 4, true);
    frames(&mut rt, 200);
    let cam = map(&mut rt).cam;
    map(&mut rt).follow(Some(p[2]));
    frames(&mut rt, 200);
    assert_eq!((map(&mut rt).cam, map(&mut rt).drive.borrow().dot), (cam, Some(world(p[2]))));
    map(&mut rt).follow(None);
    frames(&mut rt, 1);
    assert_eq!(map(&mut rt).drive.borrow().dot, None);
}

#[test]
fn a_replay_glides_along_the_path() {
    let mut rt = blank();
    map(&mut rt).trace(lap(20));
    map(&mut rt).replay(5);
    frames(&mut rt, 60);
    map(&mut rt).replay(9);
    frames(&mut rt, 30);
    let drive = map(&mut rt).drive.borrow();
    let behind = drive.behind.unwrap();
    assert!((5.5..6.5).contains(&behind), "from index 4 to 8: {behind}");
    assert_eq!(drive.dot, drive.at(behind));
}

#[test]
fn tiles_come_back_once_online() {
    static ONLINE: AtomicBool = AtomicBool::new(false);
    let mut rt = editing(preset(), |m| {
        m.tiles.fetch = |layer, url, on_disk| match ONLINE.load(Ordering::Relaxed) {
            true => tiles::drawn(layer, url, on_disk),
            false => offline(layer, url, on_disk),
        }
    });
    let ready = |m: &Map| {
        let tiles = m.base.tiles(m.layer.level(m.base.zoom));
        tiles.iter().all(|&t| m.tiles.get(m.layer, t).is_some_and(|i| i.is_ready() && i.error().is_none()))
    };
    until(&mut rt, |m| m.tiles.any_failed());
    assert!(!ready(map(&mut rt)));
    frames(&mut rt, 1);
    assert!(rt.next_wake().is_some(), "tries again by itself");
    ONLINE.store(true, Ordering::Relaxed);
    until(&mut rt, |m| ready(m) && !m.tiles.any_failed());
}

#[test]
fn nothing_is_asked_for_once_the_screen_is_left() {
    let mut rt = editing(preset(), |m| m.tiles.fetch = offline);
    until(&mut rt, |m| m.tiles.any_failed());
    rt.update(|s, _| s.push(Route::Tracks));
    frames(&mut rt, 600);
    assert_eq!(rt.next_wake(), None);
}

#[test]
fn tiles_in_memory_are_limited() {
    let mut rt = app();
    for x in 0..100 {
        map(&mut rt).tiles.want(Layer::Streets, &[(12, 4 * x, 7), (12, 4 * x + 1, 7), (12, 4 * x + 2, 7)]);
        until(&mut rt, |m| m.tiles.held.values().all(|(image, _)| image.is_ready()));
        assert!(map(&mut rt).tiles.held.len() <= tiles::KEEP + 3, "{}", map(&mut rt).tiles.held.len());
    }
    assert!(map(&mut rt).tiles.get(Layer::Streets, (12, 0, 7)).is_none());
    assert!(map(&mut rt).tiles.get(Layer::Streets, (12, 4 * 90, 7)).is_some());
}

#[test]
fn the_layer_button_names_the_other_and_credits_its_source() {
    let mut rt = app();
    assert!(shows(&rt, "Tiles © Esri"));
    rt.click_by_role("button", "Streets");
    frames(&mut rt, 1);
    assert!(shows(&rt, "© OpenStreetMap contributors") && shows(&rt, "Satellite"));
}

#[test]
fn a_found_place_is_flown_to() {
    let mut rt = app();
    rt.update(|s, _| s.editor.map.found(Ok(found())));
    frames(&mut rt, 1);
    rt.click_by_role("button", "Foetz, Mondercange, Luxembourg");
    frames(&mut rt, 1);
    assert_eq!((map(&mut rt).cam.center, map(&mut rt).places.len()), (world(found()[1].at), 0));
    for (reply, note) in [(Ok(vec![]), Note::NoPlaces), (Err("no network".to_string()), Note::Failed("no network".into()))] {
        map(&mut rt).found(reply);
        assert_eq!(map(&mut rt).note, Some(note));
    }
}

/// Renders the first preset in the editor, its map `set`, once its tiles are in: dark, or small and light;
/// over a `keyboard`, typing its name.
fn snap(name: &str, size: (f32, f32), keyboard: f32, set: fn(&mut Map)) {
    let small = size == SMALL;
    let config = HeadlessStepperConfig::default().size(size.0, size.1).dark(!small).scale(2.0);
    let mut stepper = App::new(crate::spec()).headless_stepper(config).unwrap();
    let s = stepper.state_mut();
    s.show(Route::Import);
    s.language = if small { Language::Portuguese } else { Language::English };
    editor::edit(s, preset());
    s.editor.name.focused = keyboard > 0.0;
    set(&mut s.editor.map);
    for i in 0.. {
        stepper.step_frame().unwrap();
        if i == 5 {
            stepper.runtime_mut().set_keyboard_inset(keyboard);
        }
        if i > 60 && map(stepper.runtime_mut()).tiles.held.values().all(|(image, _)| image.is_ready()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let frame = stepper.step_and_read_rgba().unwrap().0;
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/snaps");
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        format!("{dir}/map-{name}-{}x{}.png", size.0, size.1),
        encode_png_rgba8(frame.width, frame.height, &frame.bytes).unwrap(),
    )
    .unwrap();
}

/// What the screens' own scenes don't show.
#[test]
#[ignore = "renders them to look at"]
fn snaps() {
    for size in [TALL, SMALL, WIDE] {
        snap("streets", size, 0.0, |m| m.layer = Layer::Streets);
        snap("search", size, 0.0, |m| m.places = long());
        snap("keyboard", size, if size == WIDE { 260.0 } else { 270.0 }, |_| {});
        snap("offline", size, 0.0, |m| {
            m.tiles.fetch = offline;
            m.found(Err("no network".into()));
        });
    }
}

#[test]
#[ignore = "asks Esri, OpenStreetMap and Nominatim"]
fn real_services() {
    let mut rt = app();
    rt.click_by_role("textbox", "Search for a place");
    rt.ime(Ime::Commit("Mondercange, Luxembourg".into()));
    rt.key(Key::Enter.into());
    until(&mut rt, |m| !m.places.is_empty());
    println!("{:?}", map(&mut rt).places);
    let at = map(&mut rt).places[0].at;
    bg::run(street_at(at), |s, name| s.editor.map.note = name.map(Note::Failed));
    until(&mut rt, |m| m.note.is_some());
    println!("{:?}", map(&mut rt).note);
    snap("real-satellite", TALL, 0.0, |m| m.tiles.fetch = tiles::http);
    snap("real-streets", TALL, 0.0, |m| (m.layer, m.tiles.fetch) = (Layer::Streets, tiles::http));
}

#[test]
#[ignore = "prints times"]
fn frame_times() {
    for waypoints in [40, 300] {
        println!("{waypoints} waypoints, a 20-minute path at 10 Hz:");
        time_frames(waypoints);
    }
}

fn time_frames(n: usize) {
    let mut stepper = App::new(crate::spec()).headless_stepper(HeadlessStepperConfig::default().size(412.0, 915.0).scale(2.625)).unwrap();
    let a = preset().waypoints;
    let along = |i: usize, n: usize| {
        let at = i as f64 / n as f64 * a.len() as f64;
        waypoint(lerp(world(a[at as usize % a.len()]), world(a[(at as usize + 1) % a.len()]), at.fract()))
    };
    let s = stepper.state_mut();
    s.show(Route::Import);
    editor::edit(s, Draft::imported("Long".into(), (0..n).map(|i| along(i, n)).collect()));
    s.editor.map.trace((0..12_000).map(|i| along(i * 10 % 12_000, 12_000)));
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
        rt.touch(1, if i == 0 { TouchPhase::Started } else { TouchPhase::Moved }, x, 250.0 + x / 3.0, rt.clock());
    });
    time("fling", &mut |rt, i| {
        if i == 0 {
            rt.touch(1, TouchPhase::Ended, 200.0, 300.0, rt.clock());
        }
        map(rt).fling = [900.0 * (i as f32 / 40.0).sin(), 500.0];
    });
    time("zoom", &mut |rt, i| {
        if i == 0 {
            map(rt).fit(None);
        }
        map(rt).cam.zoom_at(if i / 60 % 2 == 0 { 1.02 } else { 1.0 / 1.02 }, [200.0, 235.0]);
    });
    time("drag", &mut |rt, i| {
        if i == 0 {
            map(rt).fit(None);
        }
        let [x, y] = at(rt, 5);
        let phase = match i {
            0 => TouchPhase::Started,
            239 => TouchPhase::Cancelled,
            _ => TouchPhase::Moved,
        };
        rt.touch(2, phase, x + (i as f32 / 9.0).sin() * 80.0, y, rt.clock());
    });
    let mut follow = |what: &str, go: fn(&mut Map, usize)| {
        time(what, &mut |rt, i| {
            let m = map(rt);
            if i == 0 {
                m.trace((0..12_000).map(|i| along(i, 12_000)));
                (m.panned, m.cam.zoom) = (false, CLOSE);
            }
            if i % 6 == 0 {
                go(m, i)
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
