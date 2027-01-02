//! Everything the views read: the data screens share, where the user is, and each screen's own state.

use std::{cell::Cell, sync::Arc};

use rune::TextEdit;
use traced_core::{store::SavedRecording, track::Track};
use uuid::Uuid;

use crate::{
    bg,
    platform::{self, PickedFile},
    prefs::{Choice, Language, Theme},
    recorder::Recorder,
    screens::{self, *},
    storage::Storage,
    track_view::Drawing,
    units::Units,
    update::{self, Release},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    History,
    SavedResults(Uuid),
    /// Lap by lap: a recording, or the session just stopped.
    Laps(Option<Uuid>),
    Speed,
    Tracks,
    ShareTrack(Uuid),
    Import,
    NewTrack,
    RecordTrack,
    EditTrack(Uuid),
    /// The session just stopped.
    Results,
    Settings,
    Live,
}

impl Route {
    /// The tab to light; `None` where none is.
    pub fn tab(self) -> Option<Route> {
        use Route::*;
        match self {
            History | SavedResults(_) | Laps(Some(_)) => Some(History),
            Tracks | ShareTrack(_) => Some(Tracks),
            Import | NewTrack | RecordTrack | EditTrack(_) => Some(Import),
            Speed | Settings => Some(self),
            Results | Laps(None) | Live => None,
        }
    }
}

/// The routes gone through, never empty.
pub struct Nav(Vec<Route>);

impl Default for Nav {
    fn default() -> Self {
        Self(vec![Route::Speed])
    }
}

impl Nav {
    pub fn route(&self) -> &Route {
        self.0.last().expect("never empty")
    }

    pub fn push(&mut self, r: Route) {
        if *self.route() != r {
            self.0.push(r);
        }
    }

    pub fn replace(&mut self, r: Route) {
        *self.0.last_mut().expect("never empty") = r;
    }

    /// `r` in place of every `Live`, which has nothing left to show.
    fn leave_live(&mut self, r: Route) {
        self.0.retain(|&was| was != Route::Live);
        self.0.push(r);
        self.0.dedup();
    }

    /// Whether there was somewhere to go back to.
    pub fn back(&mut self) -> bool {
        (self.0.len() > 1).then(|| self.0.pop()).is_some()
    }
}

pub struct State {
    pub storage: Storage,
    pub nav: Nav,
    pub units: Units,
    pub language: Language,
    pub theme: Theme,
    /// Whether the welcome is done.
    pub onboarded: bool,
    pub saved_tracks: Vec<Arc<Track>>,
    /// Newest first.
    pub recordings: Vec<SavedRecording>,
    pub recorder: Recorder,
    /// Newer releases, newest first; `None` while checking.
    pub releases: Option<Result<Vec<Release>, String>>,
    /// The language of `releases`, and the one the last view was in.
    pub checked_in: &'static str,
    pub shown_in: Cell<&'static str>,
    /// The theme the system's bars were last told.
    pub bars: Option<Theme>,
    /// A file another app opened, until the editor imports it.
    pub incoming: Option<PickedFile>,
    /// The `theme` scene, shown in place of the app.
    pub gallery: Option<TextEdit>,

    pub shell: shell::Ui,
    pub guide: guide::Ui,
    pub speed: speed::Ui,
    pub tracks: screens::tracks::Ui,
    pub live: live::Ui,
    pub editor: editor::Ui,
    pub import: import::Ui,
    pub capture: capture::Ui,
    pub history: history::Ui,
    pub saved_results: saved_results::Ui,
    pub results: results::Ui,
    pub report: report::Ui,
    pub lap_chart: lap_chart::Ui,
    pub settings: settings::Ui,
    pub backup: backup::Ui,
    pub updates: updates::Ui,
    pub share: share::Ui,
    pub onboarding: onboarding::Ui,
}

impl State {
    pub fn new(storage: Storage) -> Self {
        let mut s = Self {
            units: Units::load(&storage),
            language: Language::load(&storage),
            theme: Theme::load(&storage),
            onboarded: false,
            saved_tracks: Vec::new(),
            recordings: Vec::new(),
            storage,
            nav: Nav::default(),
            recorder: Recorder::new(),
            releases: None,
            checked_in: "",
            shown_in: Cell::new(""),
            bars: None,
            incoming: None,
            gallery: None,
            shell: Default::default(),
            guide: Default::default(),
            speed: Default::default(),
            tracks: Default::default(),
            live: Default::default(),
            editor: Default::default(),
            import: Default::default(),
            capture: Default::default(),
            history: Default::default(),
            saved_results: Default::default(),
            results: Default::default(),
            report: Default::default(),
            lap_chart: Default::default(),
            settings: Default::default(),
            backup: Default::default(),
            updates: Default::default(),
            share: Default::default(),
            onboarding: Default::default(),
        };
        s.reload();
        s.leave_capture();
        if s.recorder.run.is_some() {
            s.push(Route::Live);
        }
        s
    }

    /// Reads preferences, tracks and recordings again, e.g. after a restore.
    pub fn reload(&mut self) {
        let storage = &self.storage;
        self.units = Units::load(storage);
        self.language = Language::load(storage);
        self.theme = Theme::load(storage);
        self.onboarded = storage.setting("onboarded").as_deref() == Some("1");
        self.saved_tracks = storage.tracks();
        let tracks = self.saved_tracks.clone();
        std::thread::spawn(move || Drawing::prepare(&tracks));
        self.recordings = storage.recordings();
    }

    /// Back in front: whatever may have changed meanwhile.
    pub fn resume(&mut self) {
        self.recorder.resume();
        if self.recorder.put_right() {
            self.recorder.refused = None;
            // As on opening it: there's no Start on it.
            if *self.route() == Route::RecordTrack {
                self.start_capture();
            }
        }
        if let Some(file) = platform::take_incoming() {
            self.incoming = Some(file);
            self.push(Route::Import);
        }
    }

    /// Looks for newer releases, their notes in the current language.
    pub fn check_updates(&mut self) {
        let lang = crate::i18n::lang();
        (self.releases, self.checked_in) = (None, lang);
        bg::run(update::check(lang), move |s, releases| {
            if s.checked_in == lang {
                s.releases = Some(releases);
            }
        });
    }

    /// Sets and saves a preference.
    pub fn choose<T: Choice>(&mut self, chosen: T) {
        chosen.save(&self.storage);
        *T::field(self) = chosen;
    }

    pub fn set_onboarded(&mut self, done: bool) {
        self.storage.put_setting("onboarded", if done { "1" } else { "0" });
        self.onboarded = done;
    }

    pub fn route(&self) -> &Route {
        self.nav.route()
    }

    pub fn push(&mut self, r: Route) {
        self.nav.push(r);
        self.enter();
    }

    pub fn replace(&mut self, r: Route) {
        self.nav.replace(r);
        self.enter();
    }

    pub fn leave_live(&mut self, r: Route) {
        self.nav.leave_live(r);
        self.enter();
    }

    /// Whether it went anywhere: `false` on the first screen.
    pub fn back(&mut self) -> bool {
        let went = self.nav.back();
        if went {
            self.enter();
        }
        went
    }

    /// `r` as the only screen, past the welcome: for scenes and tests.
    pub fn show(&mut self, r: Route) {
        self.onboarded = true;
        self.nav = Nav(vec![r]);
        self.enter();
    }

    /// A screen starts afresh each time it's entered.
    fn enter(&mut self) {
        self.recorder.refused = None;
        self.leave_capture();
        match *self.route() {
            Route::History => self.history = Default::default(),
            Route::SavedResults(_) => {
                self.saved_results = Default::default();
                (self.results, self.report, self.lap_chart) = Default::default();
            }
            // It shows what the results it was opened from have loaded.
            Route::Laps(_) => self.lap_chart = Default::default(),
            Route::Speed => self.speed = Default::default(),
            Route::Tracks => self.tracks = Default::default(),
            Route::ShareTrack(_) => self.share = Default::default(),
            Route::Import => self.import = Default::default(),
            Route::NewTrack | Route::EditTrack(_) => self.editor = Default::default(),
            Route::RecordTrack => self.capture = Default::default(),
            Route::Results => (self.results, self.report, self.lap_chart) = Default::default(),
            Route::Settings => (self.settings, self.backup, self.updates) = Default::default(),
            Route::Live => self.live = live::Ui::new(&self.recorder),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_goes_back_to_the_first_screen_and_no_further() {
        let mut s = State::new(Storage::memory());
        assert_eq!(*s.route(), Route::Speed);
        assert!(!s.back());
        s.push(Route::Tracks);
        s.push(Route::Tracks);
        s.push(Route::ShareTrack(Uuid::nil()));
        s.replace(Route::History);
        assert_eq!(*s.route(), Route::History);
        assert!(s.back() && *s.route() == Route::Tracks);
        assert!(s.back() && *s.route() == Route::Speed);
        assert!(!s.back());
    }

    #[test]
    fn screens_start_afresh() {
        let mut s = State::new(Storage::memory());
        s.show(Route::Settings);
        assert_eq!(s.route().tab(), Some(Route::Settings));
        assert_eq!(Route::SavedResults(Uuid::nil()).tab(), Some(Route::History));
        assert_eq!(Route::Live.tab(), None);
    }
}
