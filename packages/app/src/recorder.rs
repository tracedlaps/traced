//! What's running (a recording, a replay or a capture) and what the screens show of it. It runs on the `bg` runtime;
//! frames only read it, so it goes on with the screen off or the activity gone.

use std::{
    cell::{Cell, RefCell},
    f32::consts::{PI, TAU},
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::{DateTime, TimeDelta, Utc};
use futures::{StreamExt, future::ready, stream::BoxStream};
use rune::{Live, LiveRev, LiveText};
use tokio::{sync::watch, task::spawn_blocking};
use traced_core::{
    clock::Clock,
    gps::{
        GPSFix, GpsError, GpsProvider, GpsStatus,
        mock::{MockGPSConfig, MockGPSProvider},
    },
    imu::{GForceSnapshot, GPeaks},
    recorder::{self, Recording, RecordingSummary, Sources},
    speedometer::SpeedometerSnapshot,
    track::{LiveSessionSnapshot, LiveStatus, Track, Waypoint},
};
use tracing::warn;
use uuid::Uuid;

#[cfg(test)]
use self::fake::{Background, DeviceGps, DeviceImu};
#[cfg(not(test))]
use crate::platform::{background::Background, gps::DeviceGps, imu::DeviceImu};
use crate::{
    bg,
    layout::{SvgPoint, svg_point},
    platform::{Check, Permission},
    state::{Route, State},
    storage::Storage,
    tracks::{PRESETS, mock_speed_kmh},
    units::{Units, delta, lap_time, long, sector_time, side},
    widgets::Gauge,
};

type Fixes = BoxStream<'static, Result<GPSFix, GpsError>>;
type Status = watch::Receiver<GpsStatus>;

/// Why the guide to letting Traced run in the background is up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Guide {
    /// On Start, on a phone whose battery manager ignores the system exemption, while Traced isn't allowed.
    Start,
    /// The last recording was killed.
    Killed,
}

pub struct Recorder {
    pub run: Option<Run>,
    /// Between a start and its `run`: the permission dialog may be up.
    pub starting: bool,
    /// Why the last start didn't, until another screen is entered.
    pub refused: Option<GpsError>,
    /// The recording just stopped; `None` while it finishes.
    pub last_summary: Option<Arc<RecordingSummary>>,
    /// The location permission; `None` without a GPS.
    pub permission: Option<Permission>,
    pub guide: Option<Guide>,
    /// Developer switches: drive the mock instead of the phone's GPS, and skip Fused.
    pub use_mock: bool,
    pub force_location_manager: bool,
    /// What changes with each fix or tick, to bind to: it moves without a rebuild.
    pub live: Handles,
    /// Not now was chosen: no `Guide::Start` again until the app restarts.
    guide_skipped: bool,
    device: Arc<Device>,
}

/// What's running, as of this frame. The view is rebuilt when its shape changes (see `Run::shape`), not with every fix.
#[derive(Clone)]
pub struct Run {
    pub kind: Kind,
    /// The track being timed.
    pub track: Option<Arc<Track>>,
    /// What the lap clocks read; a replay's speed is set through it.
    pub clock: Clock,
    pub fix: Option<GPSFix>,
    pub speed: SpeedometerSnapshot,
    pub session: Option<LiveSessionSnapshot>,
    /// `None` without an accelerometer.
    pub g: Option<GForceSnapshot>,
    /// A capture's path so far.
    pub trace: Arc<[Waypoint]>,
    /// Its fixes ran out: it's only waiting to be stopped.
    pub ended: bool,
    /// `None` in a scene.
    feed: Option<Feed>,
}

#[derive(Clone, Default)]
pub enum Kind {
    #[default]
    Recording,
    /// A saved recording and its fixes, to show the whole path.
    Replay(Uuid, Arc<[GPSFix]>),
    /// Tracing a path to make a track from: neither saved nor timed.
    Capture,
}

/// Where a `Run` reads from.
#[derive(Clone)]
struct Feed {
    fix: watch::Receiver<Option<GPSFix>>,
    speed: watch::Receiver<SpeedometerSnapshot>,
    session: Option<watch::Receiver<LiveSessionSnapshot>>,
    g: Option<watch::Receiver<GForceSnapshot>>,
    trace: Option<watch::Receiver<Arc<[Waypoint]>>>,
    /// The mock's own.
    status: Option<Status>,
}

pub struct Handles {
    pub status: LiveText,
    /// `status` in short while there's a fix, and whether there is: 1 or 0.
    pub gps: LiveText,
    pub fixed: Live<f32>,
    /// Without its unit.
    pub speed: LiveText,
    pub top: LiveText,
    pub average: LiveText,
    pub distance: LiveText,
    pub time: LiveText,
    pub lap: LiveText,
    pub sector: LiveText,
    pub delta: LiveText,
    pub dot: Dot,
    pub dial: Dial,
    pub gauge: Gauge,
}

impl Default for Handles {
    fn default() -> Self {
        let text = || LiveText::new("");
        Self {
            status: text(),
            gps: text(),
            fixed: Live::new(0.0),
            speed: text(),
            top: text(),
            average: text(),
            distance: text(),
            time: text(),
            lap: text(),
            sector: text(),
            delta: text(),
            dot: Dot::default(),
            dial: Dial::default(),
            gauge: Gauge::default(),
        }
    }
}

/// The g-dial's moving parts: a ball in a bowl, rolling opposite the acceleration.
pub struct Dial {
    /// The ball's place from the middle, in points: `Dial::BOWL` at 1 g or more.
    pub ball: Live<[f32; 2]>,
    /// The g now on each side it rolls to: up (braking), down, left (turning right) and right.
    pub sides: [LiveText; 4],
    /// Each side's most so far, and its revision, for a canvas to redraw by.
    pub peaks: Rc<Cell<GPeaks>>,
    pub peaks_rev: LiveRev,
}

impl Default for Dial {
    fn default() -> Self {
        let sides = std::array::from_fn(|_| LiveText::new("0.0"));
        Self { ball: Live::new([0.0; 2]), sides, peaks: Rc::default(), peaks_rev: LiveRev::new() }
    }
}

impl Dial {
    pub const BOWL: f32 = 35.0;

    pub fn show(&self, g: GForceSnapshot) {
        let (lat, lon) = (g.lateral_g, g.longitudinal_g);
        let k = Self::BOWL / lat.hypot(lon).max(1.0);
        self.ball.set([-lat * k, lon * k]);
        for (side, g) in self.sides.iter().zip([-lon, lon, lat, -lat]) {
            side.set(format!("{:.1}", g.max(0.0).abs()));
        }
        if self.peaks.replace(g.peaks) != g.peaks {
            self.peaks_rev.bump();
        }
    }
}

/// Where the run is on its track, in the points of the view drawing it.
pub struct Dot {
    at: Cell<Option<SvgPoint>>,
    fit: Cell<(f32, [f32; 2])>,
    shown: Live<[f32; 2]>,
    /// Clockwise from up, in radians, past a turn rather than back round; and where it was last worked out.
    pub heading: Live<f32>,
    turned: Cell<SvgPoint>,
}

impl Default for Dot {
    fn default() -> Self {
        Self { at: Cell::default(), fit: Cell::default(), shown: Live::new([0.0; 2]), heading: Live::new(0.0), turned: Cell::default() }
    }
}

impl Dot {
    /// The position as `origin + metres × scale`; `start`'s until there is one.
    pub fn fit(&self, scale: f32, origin: [f32; 2], start: SvgPoint) -> &Live<[f32; 2]> {
        if self.fit.replace((scale, origin)) != (scale, origin) || self.at.get().is_none() {
            self.shown.snap(self.point(self.at.get().unwrap_or(start)));
        }
        &self.shown
    }

    /// To `at`, turned the way it went, or to `heading` (degrees) before it's gone anywhere.
    fn go(&self, at: SvgPoint, heading: Option<f32>) {
        let to = self.point(at);
        if self.at.replace(Some(at)).is_none() {
            self.shown.snap(to);
            self.heading.snap(heading.unwrap_or(0.0).to_radians());
            return self.turned.set(at);
        }
        self.shown.set(to);
        let (dx, dy) = (at.0 - self.turned.get().0, at.1 - self.turned.get().1);
        // Less is the GPS wandering.
        if dx.hypot(dy) >= 2.0 {
            let (was, to) = (self.heading.get(), dx.atan2(-dy) as f32);
            self.heading.set(was + (to - was + PI).rem_euclid(TAU) - PI);
            self.turned.set(at);
        }
    }

    fn point(&self, (x, y): SvgPoint) -> [f32; 2] {
        let (scale, [ox, oy]) = self.fit.get();
        [ox + x as f32 * scale, oy + y as f32 * scale]
    }
}

/// The phone, as far as it has these.
struct Device {
    gps: Option<DeviceGps>,
    imu: Option<DeviceImu>,
    background: Option<Background>,
    /// How many `Awake`s there are: one recording may still be saving as the next starts.
    awake: Mutex<usize>,
}

/// Keeps the phone from stopping what's running, until it's saved. Doesn't wait for a frame: in the background there are none.
struct Awake(Arc<Device>);

impl Awake {
    fn new(device: &Arc<Device>) -> Self {
        let mut awake = device.awake.lock().unwrap();
        if *awake == 0 {
            device.set_recording(true);
        }
        *awake += 1;
        Self(device.clone())
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        let mut awake = self.0.awake.lock().unwrap();
        *awake -= 1;
        if *awake == 0 {
            self.0.set_recording(false);
        }
    }
}

struct Running {
    recording: Recording,
    /// Its id in the store; `None` if it isn't being saved.
    saved: Option<Uuid>,
    run: Run,
    awake: Awake,
}

/// What a start gives, once it's allowed.
struct Started {
    kind: Kind,
    recording: Recording,
    saved: Option<Uuid>,
    status: Option<Status>,
}

// Android's UI thread lives as long as the process, its activity (and so the `State`) maybe not:
// what's running is kept here, and a new `State` picks it up.
thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    static DEVICE: Arc<Device> = Arc::new(Device::new());
}

impl Device {
    fn new() -> Self {
        let gps = DeviceGps::new().inspect_err(|e| warn!("no device GPS: {e}")).ok();
        if let Some(gps) = &gps {
            wake_on(gps.status());
        }
        Self { gps, imu: DeviceImu::new(), background: Background::new(), awake: Mutex::default() }
    }

    fn permission(&self) -> Option<Permission> {
        self.gps.as_ref()?.permission().inspect_err(|e| warn!("location permission: {e}")).ok()
    }

    fn check(&self) -> Option<Check> {
        self.background.as_ref()?.check().inspect_err(|e| warn!("background check: {e}")).ok()
    }

    fn set_recording(&self, on: bool) {
        if let Some(Err(e)) = self.background.as_ref().map(|b| b.set_recording(on)) {
            warn!("set recording: {e}");
        }
    }

    /// Asks for the location permission if needed; blocks until the user answers.
    fn fixes(&self, force_location_manager: bool) -> Result<Fixes, GpsError> {
        let gps = self.gps.as_ref().ok_or(GpsError::DeviceNotFound)?;
        if gps.request_permission()? != Permission::Granted {
            return Err(GpsError::PermissionDenied);
        }
        if !gps.location_enabled()? {
            return Err(GpsError::LocationDisabled);
        }
        Ok(gps.stream(force_location_manager))
    }
}

impl Recorder {
    /// Picks up what's still running from an earlier `State`.
    pub(crate) fn new() -> Self {
        let device = DEVICE.with(Arc::clone);
        let run = RUNNING.with_borrow(|r| r.as_ref().map(|r| r.run.clone()));
        let killed = run.is_none() && device.check().is_some_and(|c| c.killed);
        Self {
            run,
            starting: false,
            refused: None,
            last_summary: None,
            permission: device.permission(),
            guide: killed.then_some(Guide::Killed),
            use_mock: !cfg!(target_os = "android"),
            force_location_manager: false,
            live: Handles::default(),
            guide_skipped: false,
            device,
        }
    }

    /// Whether another start would be ignored.
    pub fn busy(&self) -> bool {
        self.starting || self.run.is_some()
    }

    /// Whether a drive is being recorded, not replayed or traced.
    pub fn recording(&self) -> bool {
        matches!(&self.run, Some(Run { kind: Kind::Recording, .. }))
    }

    /// The saved recording being replayed.
    pub fn replaying(&self) -> Option<Uuid> {
        match self.run.as_ref()?.kind {
            Kind::Replay(id, _) => Some(id),
            _ => None,
        }
    }

    fn capturing(&self) -> bool {
        matches!(&self.run, Some(Run { kind: Kind::Capture, .. }))
    }

    /// Reads what's running, for `poll`: whether the view must be rebuilt.
    pub fn poll(&mut self, units: Units) -> bool {
        let rebuild = self.run.as_mut().is_some_and(|run| {
            let shape = run.shape();
            run.read();
            run.shape() != shape
        });
        self.show(units);
        rebuild
    }

    /// Puts the numbers in their handles.
    pub fn show(&self, units: Units) {
        let live = &self.live;
        let mock = self.run.as_ref().and_then(|r| r.feed.as_ref()?.status.clone());
        let status = mock.or_else(|| Some(self.device.gps.as_ref()?.status()));
        let status = status.map_or_else(Default::default, |s| *s.borrow());
        let fix =
            if let GpsStatus::Fixed { accuracy_m, .. } = status { Some(t!("gps-short", accuracy: units.length(accuracy_m))) } else { None };
        live.fixed.set(if fix.is_some() { 1.0 } else { 0.0 });
        live.status.set(gps_status(status, units));
        live.gps.set(fix.unwrap_or_else(|| gps_status(status, units)));
        let Some(run) = &self.run else { return };
        live.speed.set(units.speed_value(run.speed.current_speed_ms));
        live.top.set(units.speed(run.speed.top_speed_ms));
        live.average.set(units.speed(run.speed.average_speed_ms));
        live.distance.set(units.distance(run.speed.distance_m));
        live.time.set(lap_time(run.speed.elapsed.as_secs_f64()));
        live.gauge.show(run.speed, units);
        if let Some(g) = run.g {
            live.dial.show(g);
        }
        if let Some(session) = &run.session {
            if let LiveStatus::InProgress { lap_anchor, sector_anchor, .. } = session.status {
                let since = |anchor| run.clock.now().saturating_duration_since(anchor).as_secs_f64();
                live.lap.set(lap_time(since(lap_anchor)));
                live.sector.set(sector_time(since(sector_anchor)));
            }
            live.delta.set(session.delta.map(delta).unwrap_or_default());
        }
        if let (Some(track), Some(fix)) = (&run.track, run.fix) {
            live.dot.go(svg_point(track, waypoint(fix)), fix.heading_deg);
        }
    }

    /// Where the phone is now: the run's latest fix, or the GPS's first if one comes soon.
    pub fn locate(&self) -> impl Future<Output = Option<Waypoint>> + Send + use<> {
        let (running, fixes) = (self.run.as_ref().map(|r| r.fix), self.device_fixes());
        async move {
            if let Some(fix) = running {
                return fix.map(waypoint);
            }
            let mut fixes = fixes.await.ok()??.filter_map(|fix| ready(fix.ok()));
            tokio::time::timeout(Duration::from_secs(20), fixes.next()).await.ok()?.map(waypoint)
        }
    }

    /// The phone's fixes; `None` on the mock.
    fn device_fixes(&self) -> impl Future<Output = Result<Option<Fixes>, GpsError>> + Send + use<> {
        let (device, mock, force) = (self.device.clone(), self.use_mock, self.force_location_manager);
        async move {
            if mock {
                return Ok(None);
            }
            let fixes = spawn_blocking(move || device.fixes(force)).await;
            fixes.unwrap_or_else(|e| Err(GpsError::Unavailable(e.to_string()))).map(Some)
        }
    }

    /// The phone's fixes and samples, or the mock driving `track` (or the first preset) with its status.
    fn sources(
        &self,
        storage: &Storage,
        track: Option<Arc<Track>>,
    ) -> impl Future<Output = Result<(Sources, Option<Status>), GpsError>> + Send + use<> {
        let (storage, device, fixes) = (storage.clone(), self.device.clone(), self.device_fixes());
        async move {
            let (fixes, imu, status) = match fixes.await? {
                Some(fixes) => (fixes, device.imu.as_ref().map(DeviceImu::stream), None),
                None => {
                    let track = track.unwrap_or_else(|| Arc::new(PRESETS[0].track.clone().build().expect("valid preset")));
                    let config = MockGPSConfig { jitter_m: 0.5, pace_jitter: 0.03, ..Default::default() };
                    let mut gps = MockGPSProvider::drive(&track, mock_speed_kmh(&track) / 3.6, config);
                    gps.init()?;
                    (gps.stream_fixes(), Some(gps.imu()), Some(gps.status()))
                }
            };
            Ok((Sources { fixes, imu, clock: Clock::default(), alignment: storage.last_alignment() }, status))
        }
    }

    fn install(&mut self, track: Option<Arc<Track>>, Started { kind, recording, saved, status }: Started, awake: Awake) {
        let run = Run::new(kind, track, &recording, status);
        self.live = Handles::default();
        self.run = Some(run.clone());
        RUNNING.set(Some(Running { recording, saved, run, awake }));
    }

    /// Lets go of what's running; dropping it stops it.
    fn uninstall(&mut self) -> Option<Running> {
        self.run = None;
        RUNNING.take()
    }

    /// Shows the guide, if this is a strict phone where Traced isn't allowed in the background.
    pub fn guide_on_start(&mut self) -> bool {
        let needed = !self.use_mock && !self.guide_skipped && self.device.check().is_some_and(|c| c.strict && !c.exempt);
        if needed {
            self.guide = Some(Guide::Start);
        }
        needed
    }

    /// Closes the guide, unless it's still needed (`false`).
    pub fn guide_done(&mut self) -> bool {
        let done = self.guide == Some(Guide::Killed) || self.device.check().is_none_or(|c| c.exempt);
        if done {
            self.guide = None;
        }
        done
    }

    /// Closes the guide even if it's still needed, until the app restarts.
    pub fn skip_guide(&mut self) {
        (self.guide, self.guide_skipped) = (None, true);
    }

    /// Whether a recording's notification still needs the user's permission (Android 13+).
    pub fn needs_notifications(&self) -> bool {
        self.device.check().is_some_and(|c| !c.notifications)
    }

    /// The app's system settings, where a blocked permission can be granted.
    pub fn open_settings(&self) {
        if let Some(Err(e)) = self.device.gps.as_ref().map(DeviceGps::open_app_settings) {
            warn!("open settings: {e}");
        }
    }

    /// Reads the permission again: it may have been changed in Settings.
    pub fn resume(&mut self) {
        self.permission = self.device.permission();
    }

    /// Whether what the last start was refused for is no longer so.
    pub fn put_right(&self) -> bool {
        match self.refused {
            Some(GpsError::PermissionDenied) => self.permission == Some(Permission::Granted),
            Some(GpsError::LocationDisabled) => self.device.gps.as_ref().is_some_and(|gps| gps.location_enabled().unwrap_or(false)),
            _ => false,
        }
    }
}

impl Run {
    /// One that reads from nothing, for scenes.
    pub fn still(kind: Kind, track: Option<Arc<Track>>) -> Self {
        Self {
            kind,
            clock: Clock::default(),
            fix: None,
            speed: Default::default(),
            session: track.as_ref().map(|_| Default::default()),
            track,
            g: None,
            trace: Arc::default(),
            ended: false,
            feed: None,
        }
    }

    fn new(kind: Kind, track: Option<Arc<Track>>, recording: &Recording, status: Option<Status>) -> Self {
        let feed = Feed {
            fix: recording.fix.clone(),
            speed: recording.speedometer.clone(),
            session: recording.session.clone(),
            g: recording.g.clone(),
            trace: recording.trace.clone(),
            status,
        };
        // The recorder writes the fix first and the speed after it, so waking on the speed has both.
        wake_on(feed.speed.clone());
        wake_on(feed.g.clone());
        wake_on(feed.trace.clone());
        wake_on(feed.status.clone());
        if let Some(session) = feed.session.clone() {
            wake_on(session.clone());
            tick(session);
        }
        let mut run = Self { clock: recording.clock.clone(), feed: Some(feed), ..Self::still(kind, track) };
        run.read();
        run
    }

    fn read(&mut self) {
        let Some(feed) = &self.feed else { return };
        self.fix = *feed.fix.borrow();
        self.speed = *feed.speed.borrow();
        self.session = feed.session.as_ref().map(|s| s.borrow().clone());
        self.g = feed.g.as_ref().map(|g| *g.borrow());
        self.trace = feed.trace.as_ref().map(|t| t.borrow().clone()).unwrap_or_default();
        self.ended = feed.fix.has_changed().is_err();
    }

    /// How many of a replay's fixes are behind.
    pub fn passed(&self) -> Option<usize> {
        let Kind::Replay(_, fixes) = &self.kind else { return None };
        Some(match self.fix {
            _ if self.ended => fixes.len(),
            Some(fix) => fixes.partition_point(|f| f.timestamp <= fix.timestamp),
            None => 0,
        })
    }

    /// What a view is built from, unlike the numbers it binds to `Handles`: a capture can be used from its second point.
    fn shape(&self) -> impl PartialEq + use<> {
        let session = self.session.clone().map(|s| LiveSessionSnapshot { delta: s.delta.map(sign), ..s });
        // The speedometer's scale and the size of its digits.
        let speed = [Units::Metric, Units::Imperial]
            .map(|u| (u.gauge(self.speed.top_speed_ms), u.speed_value(self.speed.current_speed_ms).len(), self.speed.top_speed_ms > 0.0));
        (self.ended, self.fix.is_some(), session, self.g.map(|g| g.aligned), self.trace.len() > 1, speed)
    }
}

/// Which side of the best, and how long: what a delta's colour and size come from.
fn sign(d: TimeDelta) -> TimeDelta {
    TimeDelta::seconds(side(d) as i64 * if long(d) { 10 } else { 1 })
}

pub fn waypoint(fix: GPSFix) -> Waypoint {
    Waypoint::new(fix.longitude, fix.latitude)
}

/// Asks for a frame with every change, and when they end.
fn wake_on<T: Send + Sync + 'static>(changes: impl Into<Option<watch::Receiver<T>>>) {
    let Some(mut changes) = changes.into() else { return };
    let post = bg::post();
    bg::spawn(async move {
        while changes.changed().await.is_ok() {
            post.wake();
        }
        post.wake();
    });
}

/// Asks for a frame at 10 Hz while a lap runs, for its clocks: the app's only timer.
fn tick(session: watch::Receiver<LiveSessionSnapshot>) {
    let post = bg::post();
    bg::spawn(async move {
        while session.has_changed().is_ok() {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if matches!(session.borrow().status, LiveStatus::InProgress { .. }) {
                post.wake();
            }
        }
    });
}

fn gps_status(status: GpsStatus, units: Units) -> String {
    match status {
        GpsStatus::Disconnected => t!("gps-off"),
        GpsStatus::Connecting => t!("gps-connecting"),
        GpsStatus::Searching => t!("gps-no-fix"),
        GpsStatus::Fixed { satellites, accuracy_m, source } => {
            t!("gps-fix", source: format!("{source:?}"), satellites: usize::from(satellites), accuracy: units.length(accuracy_m))
        }
    }
}

/// Why a start was refused, for the user.
pub fn refusal(e: &GpsError) -> String {
    match e {
        GpsError::PermissionDenied => t!("gps-permission-denied"),
        GpsError::LocationDisabled => t!("gps-location-disabled"),
        GpsError::DeviceNotFound => t!("gps-no-device"),
        GpsError::Unavailable(detail) => t!("gps-unavailable", detail: detail.clone()),
    }
}

/// What starts and ends a run: each also moves the screen.
impl State {
    /// Records a drive, timed on `track` or for its speed alone, and shows it live.
    /// Else the guide comes up, or `recorder.refused` says why not.
    pub fn start(&mut self, track: Option<Arc<Track>>) {
        if self.recorder.busy() || self.recorder.guide_on_start() {
            return;
        }
        let (storage, sources) = (self.storage.clone(), self.recorder.sources(&self.storage, track.clone()));
        self.run(track.clone(), async move {
            let (sources, status) = sources.await?;
            let started_at = Utc::now();
            let reference = track.as_deref().and_then(|t| storage.reference(t));
            let (saved, journal) = storage.begin(started_at, track.as_deref()).unzip();
            let recording = recorder::Recorder::start(sources, track, reference, false, started_at, journal);
            Ok(Started { kind: Kind::Recording, recording, saved, status })
        });
    }

    /// Plays saved recording `id` back live, timed on `track` again and not saved; only around `timed` (from, to), if given.
    pub fn replay(&mut self, id: Uuid, track: Option<Arc<Track>>, timed: Option<(DateTime<Utc>, DateTime<Utc>)>) {
        let storage = self.storage.clone();
        self.run(track.clone(), async move {
            let (fixes, samples) = storage.replay_data(id).ok_or_else(|| GpsError::Unavailable("nothing recorded".into()))?;
            let reference = track.as_deref().and_then(|t| storage.reference(t));
            let kind = Kind::Replay(id, fixes.as_slice().into());
            let sources = Sources::replay(fixes, samples, 1.0, timed);
            let recording = recorder::Recorder::start(sources, track, reference, false, Utc::now(), None);
            Ok(Started { kind, recording, saved: None, status: None })
        });
    }

    /// Traces a drive or walk to make a track from. It lasts as long as `Route::RecordTrack`, which must be entered first.
    pub fn start_capture(&mut self) {
        let sources = self.recorder.sources(&self.storage, None);
        self.run(None, async move {
            let (sources, status) = sources.await?;
            let recording = recorder::Recorder::start(sources, None, None, true, Utc::now(), None);
            Ok(Started { kind: Kind::Capture, recording, saved: None, status })
        });
    }

    /// Stops the capture; `done` gets its path's waypoints.
    pub fn end_capture(&mut self, done: impl FnOnce(&mut State, Vec<Waypoint>) + Send + 'static) {
        if self.recorder.capturing()
            && let Some(Running { recording, awake, .. }) = self.recorder.uninstall()
        {
            let finish = async move {
                let path = recording.stop().await.trace.unwrap_or_default();
                drop(awake);
                path
            };
            bg::run(finish, done);
        }
    }

    /// Drops the capture once its screen is left.
    pub fn leave_capture(&mut self) {
        if self.recorder.capturing() && *self.route() != Route::RecordTrack {
            self.recorder.uninstall();
        }
    }

    /// Stops the recording, saving it, or the replay; shows its results.
    pub fn stop(&mut self) {
        let Some(Running { recording, saved, run, awake }) = self.recorder.uninstall() else { return };
        if let Kind::Replay(id, _) = run.kind {
            return self.leave_live(Route::SavedResults(id));
        }
        self.recorder.last_summary = None;
        self.leave_live(Route::Results);
        let storage = self.storage.clone();
        let finish = async move {
            let summary = recording.stop().await;
            if let Some(id) = saved {
                storage.finish(id, &summary);
            }
            drop(awake);
            (Arc::new(summary), storage.recordings())
        };
        bg::run(finish, |s, (summary, recordings)| {
            s.recorder.last_summary = Some(summary);
            s.recordings = recordings;
        });
    }

    /// Asks for the location permission if it's needed, then runs `done`.
    pub fn request_location(&mut self, done: impl FnOnce(&mut State) + Send + 'static) {
        self.ask(|d| d.gps.as_ref().map(|gps| gps.request_permission().map(|_| ())), done);
    }

    /// Asks to show notifications if it's needed, then runs `done`.
    pub fn request_notifications(&mut self, done: impl FnOnce(&mut State) + Send + 'static) {
        self.ask(|d| d.background.as_ref().map(Background::request_notifications), done);
    }

    fn ask(&mut self, ask: fn(&Device) -> Option<Result<(), GpsError>>, done: impl FnOnce(&mut State) + Send + 'static) {
        let device = self.recorder.device.clone();
        let answer = move || ask(&device).transpose().inspect_err(|e| warn!("permission: {e}"));
        bg::run(async { spawn_blocking(answer).await.is_ok() }, |s, _| {
            s.recorder.resume();
            done(s);
        });
    }

    fn run(&mut self, track: Option<Arc<Track>>, start: impl Future<Output = Result<Started, GpsError>> + Send + 'static) {
        if self.recorder.busy() {
            return;
        }
        (self.recorder.starting, self.recorder.refused) = (true, None);
        let device = self.recorder.device.clone();
        bg::run(async move { start.await.map(|started| (started, Awake::new(&device))) }, |s, started| {
            s.recorder.starting = false;
            s.recorder.resume();
            match started {
                // Its screen was left meanwhile.
                Ok((Started { kind: Kind::Capture, .. }, _)) if *s.route() != Route::RecordTrack => {}
                Ok((started, awake)) => {
                    s.recorder.install(track, started, awake);
                    if !s.recorder.capturing() {
                        s.push(Route::Live);
                    }
                }
                Err(e) => s.recorder.refused = Some(e),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rune::Runtime;

    use super::*;
    use crate::test;

    /// The app on a preset, its mock started from Speed.
    fn started() -> Runtime<State> {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        let track = rt.state.saved_tracks[0].clone();
        rt.state.start(Some(track));
        test::until(&mut rt, |s| *s.route() == Route::Live);
        rt
    }

    fn driving(s: &State) -> bool {
        s.recorder.run.as_ref().is_some_and(|r| r.fix.is_some())
    }

    /// A phone that answers so, instead of the mock.
    fn phone(rt: &mut Runtime<State>, gps: Option<(Permission, bool)>, check: Check) {
        let gps = gps.map(|(permission, location)| DeviceGps { permission, location });
        let background = Some(Background { check, ..Default::default() });
        rt.state.recorder.device = Arc::new(Device { gps, imu: None, background, awake: Mutex::default() });
        rt.state.recorder.use_mock = false;
    }

    #[test]
    fn a_drive_is_recorded_without_frames_and_saved() {
        let mut rt = started();
        let id = RUNNING.with_borrow(|r| r.as_ref().unwrap().saved.unwrap());
        rt.state.push(Route::History);
        std::thread::sleep(Duration::from_millis(2500));
        assert!(rt.state.storage.fixes(id).len() >= 2, "journalled as they come, with no frame drawn");
        rt.click_by_role("button", "Recording · back to live");
        test::until(&mut rt, |s| s.recorder.live.speed.get().parse::<f64>().is_ok_and(|v| v > 0.0));
        rt.click_by_role("button", "Stop");
        assert_eq!(*rt.state.route(), Route::Results);
        test::until(&mut rt, |s| s.recorder.last_summary.is_some());
        let s = &rt.state;
        assert_eq!((s.recordings.len(), s.recorder.busy()), (1, false));
        assert_eq!(s.storage.fixes(id).len(), s.recorder.last_summary.as_ref().unwrap().fixes.len());
    }

    /// The app at Speed, its mock on a phone with a service: whether that runs, and how often it was switched.
    fn with_service() -> (Runtime<State>, watch::Receiver<(bool, usize)>) {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        phone(&mut rt, None, Check::default());
        rt.state.recorder.use_mock = true;
        let service = rt.state.recorder.device.background.as_ref().unwrap().service.subscribe();
        (rt, service)
    }

    /// Until the service was switched `to`, without a frame, as in the background.
    fn switched(service: &watch::Receiver<(bool, usize)>, to: (bool, usize)) {
        let mut service = service.clone();
        let wait = async move { tokio::time::timeout(Duration::from_secs(3), service.wait_for(|&s| s == to)).await.is_ok() };
        assert!(futures::executor::block_on(bg::spawn(wait)).unwrap(), "the service was never {to:?}");
    }

    #[test]
    fn the_service_runs_from_start_to_saved() {
        let (mut rt, service) = with_service();
        rt.state.start(None);
        switched(&service, (true, 1));
        assert!(rt.state.recorder.run.is_none(), "no frame yet");
        test::until(&mut rt, driving);
        rt.state.stop();
        switched(&service, (false, 2));
        assert_eq!(rt.state.storage.recordings().len(), 1, "switched off before it was saved");
    }

    #[test]
    fn the_service_outlasts_a_stop_followed_by_a_start() {
        let (mut rt, service) = with_service();
        rt.state.start(None);
        test::until(&mut rt, driving);
        let storage = rt.state.storage.clone();
        rt.state.stop();
        rt.state.start(None);
        test::until(&mut rt, |s| driving(s) && s.recordings.len() == 1);
        assert!(service.borrow().0);
        rt.state.stop();
        test::until(&mut rt, |_| storage.recordings().len() == 2 && !service.borrow().0);

        // However the two overlap.
        let device = rt.state.recorder.device.clone();
        let n = service.borrow().1;
        let (last, next) = (Awake::new(&device), Awake::new(&device));
        drop(last);
        assert_eq!(*service.borrow(), (true, n + 1));
        drop(next);
        assert_eq!(*service.borrow(), (false, n + 2));
    }

    #[test]
    fn the_service_runs_for_captures_and_replays() {
        let (mut rt, service) = with_service();
        rt.state.push(Route::RecordTrack);
        rt.state.start_capture();
        switched(&service, (true, 1));
        test::until(&mut rt, |s| s.recorder.capturing());
        rt.state.end_capture(|_, _| ());
        switched(&service, (false, 2));

        rt.state.start_capture();
        rt.state.back();
        switched(&service, (true, 3));
        test::until(&mut rt, |s| !s.recorder.starting);
        assert_eq!(*service.borrow(), (false, 4), "left before it started");

        let track = rt.state.saved_tracks[0].clone();
        let id = test::saved_drive(&mut rt.state, &track, 60);
        rt.state.replay(id, None, None);
        switched(&service, (true, 5));
        test::until(&mut rt, |s| s.recorder.replaying().is_some());
        rt.state.stop();
        assert_eq!(*service.borrow(), (false, 6));

        rt.state.replay(Uuid::nil(), None, None);
        test::until(&mut rt, |s| s.recorder.refused.is_some());
        assert_eq!(*service.borrow(), (false, 6), "nothing to replay");
    }

    #[test]
    fn a_new_state_picks_the_recording_up() {
        let mut rt = started();
        let storage = rt.state.storage.clone();
        rt.state = State::new(storage);
        assert_eq!(*rt.state.route(), Route::Live);
        assert!(rt.state.recorder.run.as_ref().unwrap().track.is_some());
        test::until(&mut rt, |s| s.recorder.run.as_ref().unwrap().fix.is_some());
        rt.state.stop();
        test::until(&mut rt, |s| s.recorder.last_summary.is_some());
        assert_eq!(rt.state.recordings.len(), 1);
    }

    #[test]
    fn each_refusal_says_why() {
        for (gps, why) in [
            (Some((Permission::Denied, true)), "precise location"),
            (Some((Permission::Blocked, true)), "precise location"),
            (Some((Permission::Granted, false)), "turned off"),
            (None, "No GPS"),
        ] {
            let mut rt = test::app();
            rt.state.show(Route::Speed);
            phone(&mut rt, gps, Check::default());
            rt.state.start(None);
            assert!(rt.state.recorder.busy());
            test::until(&mut rt, |s| !s.recorder.starting);
            let refused = refusal(rt.state.recorder.refused.as_ref().unwrap());
            assert!(refused.contains(why), "{refused}");
            assert!(*rt.state.route() == Route::Speed && !rt.state.recorder.busy());
            assert_eq!(rt.state.recorder.device.background.as_ref().unwrap().service.borrow().1, 0);
            rt.state.push(Route::Tracks);
            assert!(rt.state.recorder.refused.is_none());
        }
    }

    #[test]
    fn put_right_in_settings_the_refusal_goes_and_a_capture_starts() {
        for gps in [(Permission::Blocked, true), (Permission::Granted, false)] {
            for (route, running) in [(Route::Speed, false), (Route::RecordTrack, true)] {
                let mut rt = test::app();
                rt.state.show(route);
                phone(&mut rt, Some(gps), Check::default());
                rt.state.start_capture();
                test::until(&mut rt, |s| s.recorder.refused.is_some());
                rt.state.resume();
                assert!(rt.state.recorder.refused.is_some(), "still so");
                phone(&mut rt, Some((Permission::Granted, true)), Check::default());
                rt.state.resume();
                assert!(rt.state.recorder.refused.is_none());
                assert_eq!(rt.state.recorder.starting, running);
                test::until(&mut rt, |s| !s.recorder.starting && s.recorder.run.is_some() == running);
            }
        }
    }

    /// As from the quick settings.
    #[test]
    fn with_location_switched_on_without_leaving_start_works_at_once() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        phone(&mut rt, Some((Permission::Granted, false)), Check::default());
        rt.state.start(None);
        test::until(&mut rt, |s| s.recorder.refused.is_some());
        phone(&mut rt, Some((Permission::Granted, true)), Check::default());
        rt.click_by_role("button", "Start");
        test::until(&mut rt, |s| *s.route() == Route::Live);
    }

    #[test]
    fn a_strict_phone_shows_the_guide_until_allowed_or_skipped() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        let strict = Check { strict: true, ..Default::default() };
        phone(&mut rt, Some((Permission::Granted, true)), strict);
        rt.state.start(None);
        let r = &mut rt.state.recorder;
        assert_eq!((r.guide, r.busy(), r.guide_done()), (Some(Guide::Start), false, false));
        r.skip_guide();
        assert!(r.guide.is_none() && !r.guide_on_start());
        r.guide_skipped = false;
        phone(&mut rt, None, Check { exempt: true, ..strict });
        let r = &mut rt.state.recorder;
        assert!(!r.guide_on_start());
        assert!(r.needs_notifications());
    }

    /// Between the laps' events, frames only move `Live` values.
    #[test]
    fn a_replay_runs_to_its_end_mostly_without_rebuilds() {
        let mut rt = test::app();
        rt.state.show(Route::History);
        let track = rt.state.saved_tracks[0].clone();
        let id = test::saved_drive(&mut rt.state, &track, 130);
        rt.state.replay(id, Some(track), None);
        test::until(&mut rt, |s| *s.route() == Route::Live);
        assert_eq!(rt.state.recorder.replaying(), Some(id));
        let clock = rt.state.recorder.run.as_ref().unwrap().clock.clone();
        clock.set_speed(40.0);
        let mut seen = BTreeSet::new();
        let (commits, mut shapes, mut laps) = (rt.stats.commits, 0, 0);
        for i in 0.. {
            let shape = rt.state.recorder.run.as_ref().unwrap().shape();
            rt.frame(10.0 + f64::from(i) * 0.016);
            let run = rt.state.recorder.run.as_ref().unwrap();
            shapes += u64::from(run.shape() != shape);
            seen.extend(run.fix.map(|f| f.timestamp));
            laps = laps.max(run.session.as_ref().unwrap().laps);
            if run.ended {
                break;
            }
            assert!(i < 2000, "still replaying");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(seen.len() > 100 && laps >= 2, "{} fixes, {laps} laps", seen.len());
        assert!(shapes < 30, "{shapes} rebuilds over {} fixes", seen.len());
        assert_eq!(rt.stats.commits - commits, shapes, "only a new shape rebuilds the view");
        rt.state.stop();
        assert_eq!(*rt.state.route(), Route::SavedResults(id));
        assert_eq!(rt.state.storage.recordings().len(), 1, "a replay isn't saved");
    }

    #[test]
    fn a_trimmed_replay_skips_to_the_start() {
        let mut rt = test::app();
        let track = rt.state.saved_tracks[0].clone();
        let id = test::saved_drive(&mut rt.state, &track, 130);
        let from = rt.state.storage.fixes(id)[60].timestamp;
        rt.state.replay(id, None, Some((from, from + TimeDelta::seconds(10))));
        // It leads in with 3 s.
        test::until(&mut rt, |s| {
            s.recorder.run.as_ref().is_some_and(|r| r.fix.is_some_and(|f| from - f.timestamp <= TimeDelta::seconds(4)))
        });
    }

    #[test]
    fn records_without_a_track() {
        let mut rt = test::app();
        rt.state.show(Route::Speed);
        rt.state.start(None);
        test::until(&mut rt, driving);
        rt.state.stop();
        test::until(&mut rt, |s| s.recorder.last_summary.is_some());
        assert!(rt.state.recordings[0].session.is_none());
    }

    #[test]
    fn a_capture_ends_with_its_screen() {
        let mut rt = test::app();
        rt.state.show(Route::Import);
        rt.state.push(Route::RecordTrack);
        rt.state.start_capture();
        test::until(&mut rt, |s| s.recorder.run.as_ref().is_some_and(|r| r.trace.len() > 1));
        assert!(rt.state.recorder.capturing());
        rt.state.back();
        assert!(!rt.state.recorder.busy());

        rt.state.push(Route::RecordTrack);
        rt.state.start_capture();
        test::until(&mut rt, |s| s.recorder.run.as_ref().is_some_and(|r| r.trace.len() > 1));
        rt.state.end_capture(|s, path| s.onboarded = path.len() < 2);
        test::until(&mut rt, |s| !s.onboarded);
        assert!(rt.state.recordings.is_empty() && !rt.state.recorder.busy());

        rt.state.start_capture();
        rt.state.back();
        test::until(&mut rt, |s| !s.recorder.starting);
        assert!(rt.state.recorder.run.is_none(), "left before it started");
    }

    #[test]
    fn the_dials_ball_rolls_opposite_and_stays_in_the_bowl() {
        let dial = Dial::default();
        dial.show(GForceSnapshot { longitudinal_g: -0.5, aligned: true, ..Default::default() });
        assert_eq!((dial.ball.get(), &*dial.sides[0].get(), &*dial.sides[1].get()), ([0.0, -17.5], "0.5", "0.0"));
        dial.show(GForceSnapshot { lateral_g: 2.0, peaks: GPeaks { right: 2.0, ..Default::default() }, ..Default::default() });
        assert_eq!((dial.ball.get(), dial.peaks.get().right), ([-Dial::BOWL, 0.0], 2.0));
    }

    #[test]
    fn locates_from_the_run() {
        let mut rt = started();
        test::until(&mut rt, |s| s.recorder.run.as_ref().unwrap().fix.is_some());
        assert!(futures::executor::block_on(rt.state.recorder.locate()).is_some());
        rt.state.stop();
        assert!(futures::executor::block_on(rt.state.recorder.locate()).is_none(), "the mock is nowhere");
    }
}

#[cfg(test)]
mod fake {
    //! A phone whose answers a test sets.

    use futures::{StreamExt, stream::BoxStream};
    use tokio::sync::watch;
    use traced_core::{
        gps::{GPSFix, GpsError, GpsStatus},
        imu::ImuSample,
    };

    use crate::platform::{Check, Permission};

    pub struct DeviceGps {
        pub permission: Permission,
        pub location: bool,
    }

    impl DeviceGps {
        pub fn new() -> Result<Self, GpsError> {
            Err(GpsError::DeviceNotFound)
        }
        pub fn permission(&self) -> Result<Permission, GpsError> {
            Ok(self.permission)
        }
        pub fn request_permission(&self) -> Result<Permission, GpsError> {
            Ok(self.permission)
        }
        pub fn location_enabled(&self) -> Result<bool, GpsError> {
            Ok(self.location)
        }
        /// Never a fix.
        pub fn stream(&self, _force_location_manager: bool) -> BoxStream<'static, Result<GPSFix, GpsError>> {
            futures::stream::pending().boxed()
        }
        pub fn status(&self) -> watch::Receiver<GpsStatus> {
            watch::Sender::new(GpsStatus::Searching).subscribe()
        }
        pub fn open_app_settings(&self) -> Result<(), GpsError> {
            Ok(())
        }
    }

    pub enum DeviceImu {}

    impl DeviceImu {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn stream(&self) -> BoxStream<'static, ImuSample> {
            match *self {}
        }
    }

    #[derive(Default)]
    pub struct Background {
        pub check: Check,
        /// Whether the service runs, and how often it was switched.
        pub service: watch::Sender<(bool, usize)>,
    }

    impl Background {
        pub fn new() -> Option<Self> {
            None
        }
        pub fn set_recording(&self, on: bool) -> Result<(), GpsError> {
            self.service.send_modify(|(was, n)| (*was, *n) = (on, *n + 1));
            Ok(())
        }
        pub fn check(&self) -> Result<Check, GpsError> {
            Ok(self.check)
        }
        pub fn request_notifications(&self) -> Result<(), GpsError> {
            Ok(())
        }
    }
}
