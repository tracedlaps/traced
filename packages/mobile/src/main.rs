use dioxus::prelude::*;

use recorder::RecorderCtx;
use uuid::Uuid;
use views::{
    EditTrack, History, Import, Live, NewTrack, Onboarded, Onboarding, RecordTrack, Results, SavedResults, Settings, ShareTrack, Shell, Speedometer, Tracks,
};

#[cfg(target_os = "android")]
mod android;
mod background;
mod gps;
mod i18n;
mod imu;
mod prefs;
mod recorder;
mod share;
mod storage;
mod tracks;
mod units;
mod update;
mod views;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    #[layout(Shell)]
        #[route("/history")]
        History {},
        #[route("/history/:id")]
        SavedResults { id: Uuid },
        #[route("/")]
        Speedometer {},
        #[route("/tracks")]
        Tracks {},
        #[route("/tracks/:id/share")]
        ShareTrack { id: Uuid },
        #[route("/editor")]
        Import {},
        #[route("/editor/new")]
        NewTrack {},
        #[route("/editor/record")]
        RecordTrack {},
        #[route("/editor/:id")]
        EditTrack { id: Uuid },
        #[route("/results")]
        Results {},
        #[route("/settings")]
        Settings {},
    #[end_layout]
    // Full screen, so nothing is mistapped mid-drive.
    #[route("/live")]
    Live {},
}

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    i18n::use_translations();
    // Root-owned, so a recording survives moving between screens.
    let ctx = use_context_provider(RecorderCtx::new);
    // The map's "my location": the WebView has no geolocation, so it's the GPS's fix.
    use_context_provider(|| ui::map::Locate(std::rc::Rc::new(move || Box::pin(async move { ctx.locate().await.map(Into::into) }))));
    let tracks = use_signal(storage::load_tracks);
    use_context_provider(|| tracks);
    prefs::use_prefs();
    let language = consume_context::<Signal<prefs::Language>>();
    let latest: update::Latest = use_resource(move || update::check(language().id().language.to_string()));
    use_context_provider(|| latest);
    // A track file opened from another app (e.g. WhatsApp), for the editor to import.
    let incoming = use_signal(storage::take_incoming);
    use_context_provider(|| incoming);
    #[cfg(target_os = "android")]
    dioxus::mobile::use_wry_event_handler(move |e, _| {
        if matches!(e, dioxus::mobile::tao::event::Event::Resumed) {
            if let Some(file) = storage::take_incoming() {
                let mut incoming = incoming;
                incoming.set(Some(file));
            }
        }
    });

    let Onboarded(onboarded) = use_context_provider(Onboarded::load);

    rsx! {
        // Release inlines it: a linked sheet loads after first paint and flashes unstyled SVGs.
        // Debug links it so `dx serve` hot-reloads CSS edits.
        if cfg!(debug_assertions) {
            document::Stylesheet { href: asset!("/assets/main.css") }
        } else {
            style { {include_str!("../assets/main.css")} }
        }
        if onboarded() {
            Router::<Route> {}
        } else {
            Onboarding {}
        }
    }
}
