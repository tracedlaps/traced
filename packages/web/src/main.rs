use dioxus::prelude::*;

mod demo;

const ICON: Asset = asset!("/assets/icon.svg");
const FONTS: &str = "https://fonts.googleapis.com/css2?family=Archivo:wdth,wght@62..125,400..900&family=IBM+Plex+Mono:wght@400;500&display=swap";
const SOURCE: &str = "https://github.com/tracedlaps/traced";
const ISSUES: &str = "https://github.com/tracedlaps/traced/issues";
const SUPPORT: &str = "mailto:support@tracedlaps.com";
const JOIN: &str = "mailto:support@tracedlaps.com?subject=Traced%20beta%20tester&body=Hi%2C%20I%27d%20like%20to%20test%20Traced.%20My%20Google%20Play%20account%3A%20";
const APK: &str = "https://github.com/tracedlaps/tracedlaps/releases/latest/download/traced.apk";

const FEATURES: [(&str, &str, &str); 6] = [
    ("accent", "Live delta", "Your gap to the all-time best lap, updated as you drive, green when you're ahead and red when you're not."),
    ("s0", "Sector times", "Split any track into sectors. The map lights up the one you're in, with a running sector clock beside it."),
    ("s2", "Circuits and runs", "Closed loops are timed in laps; one-way tracks like a mountain descent are timed start to finish."),
    ("s1", "Draw or record tracks", "Tap waypoints on a street or satellite map, drive the route once to record it, or import a GPX, KML or CSV file."),
    ("muted", "Speedometer", "No track needed: current, top and average speed plus distance, in km/h."),
    ("fg", "History and splits", "Every recording is kept with its laps, splits and personal bests, even when the app closes mid-session."),
];

const STEPS: [(&str, &str); 4] = [
    ("Email us your Google account", "Send the address you use on Google Play. We add it to the testers list."),
    ("Open the invite on your phone", "We reply with the opt-in link. Tap \"Become a tester\"."),
    ("Install from Google Play", "Same store, same updates. Traced arrives like any other app."),
    ("Keep it for 14 days", "Google releases Traced to everyone once 12 testers have stayed opted in for 14 days."),
];

#[derive(Routable, Clone, PartialEq)]
enum Route {
    #[layout(Layout)]
        #[route("/")]
        Home {},
        #[route("/changelog")]
        Changelog {},
        #[route("/privacy")]
        Privacy {},
        #[route("/terms")]
        Terms {},
}

fn main() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    rsx! {
        document::Link { rel: "icon", href: ICON }
        document::Link { rel: "stylesheet", href: FONTS }
        // Release inlines it: a linked sheet loads after first paint and flashes unstyled SVGs.
        // Debug links it so `dx serve` hot-reloads CSS edits.
        if cfg!(debug_assertions) {
            document::Stylesheet { href: asset!("/assets/main.css") }
        } else {
            style { {include_str!("../assets/main.css")} }
        }

        Router::<Route> {}
    }
}

#[component]
fn Layout() -> Element {
    rsx! {
        div { class: "wrap",
            header {
                Link { class: "brand", to: Route::Home {}, Logo {} "TRACED" }
                nav {
                    a { href: "/#features", "Features" }
                    a { href: "/#install", "Join the beta" }
                    Link { to: Route::Changelog {}, "Changelog" }
                    a { href: SOURCE, "GitHub" }
                }
            }
            Outlet::<Route> {}
            footer {
                span { "Traced · made with Rust and Dioxus" }
                span { class: "links",
                    Link { to: Route::Changelog {}, "Changelog" }
                    Link { to: Route::Privacy {}, "Privacy" }
                    Link { to: Route::Terms {}, "Terms" }
                    a { href: SOURCE, "GitHub" }
                    a { href: SUPPORT, "Support" }
                }
            }
        }
    }
}

#[component]
fn Home() -> Element {
    // Arriving from another page at /#features: the browser looked for the anchor before it rendered.
    use_effect(|| _ = document::eval("location.hash && document.querySelector(location.hash)?.scrollIntoView()"));
    rsx! {
        document::Title { "Traced · GPS lap timer for Android" }
        div { class: "hero", id: "top",
            div {
                p { class: "label", "GPS lap timer for Android · Closed beta" }
                h1 { "Race your " em { "best lap." } " Every lap." }
                p { class: "lede",
                    "Draw a circuit or a downhill run on the map, set your sectors, and go. Traced times every lap from your phone's GPS and shows "
                    b { "live how far ahead or behind your best" }
                    " you are."
                }
                div { class: "get",
                    Join {}
                    dl { class: "meta",
                        dt { "Status" } dd { "Closed beta on Google Play" }
                        dt { "Later" } dd { "One-time Pro unlock" }
                        dt { "Languages" } dd { "English, Português" }
                    }
                }
            }
            div { class: "device",
                demo::Phone {}
                p { class: "caption label", "The Live screen, lapping Mondercange" }
            }
        }

        section { id: "features",
            p { class: "label", "What it does" }
            h2 { "Built for the stopwatch in your head" }
            p { class: "intro", "Everything you'd want from a timing transponder, on the phone already in your pocket." }
            dl { class: "specs",
                for (color, title, text) in FEATURES {
                    div { class: "spec",
                        dt { i { background: "var(--{color})" } "{title}" }
                        dd { "{text}" }
                    }
                }
            }
            p { class: "intro",
                "For race tracks, karting circuits and other closed areas only. Never use Traced to time yourself on public roads. "
                Link { to: Route::Terms {}, "Terms of use" } "."
            }
        }

        section { id: "install",
            div { class: "install",
                div {
                    p { class: "label", "Closed beta" }
                    h2 { "Help Traced reach the Play Store" }
                    p { class: "intro",
                        "Traced is in closed testing on Google Play and needs 12 testers before it can go public. Free to test, but expect rough edges: found a bug or missing something? "
                        a { href: ISSUES, "Open an issue" } " or "
                        a { href: SUPPORT, "email us" } "."
                    }
                    Join {}
                    p { class: "intro alt",
                        "Rather skip the store? "
                        a { href: APK, "Download the APK" } " instead."
                    }
                }
                ol { class: "steps",
                    for (title, text) in STEPS {
                        li { div { b { "{title}" } span { "{text}" } } }
                    }
                }
            }
        }

        section {
            div { class: "local",
                div { class: "big", "Offline." br {} "Yours." }
                div {
                    p { "Tracks and recordings live only on your phone. No account, no cloud, no tracking." }
                    p { "Export a backup file whenever you want a copy, and restore it on a new phone." }
                    p { "Open source under the GPL: " a { href: SOURCE, "read the code on GitHub" } "." }
                }
            }
        }
    }
}

#[component]
fn Changelog() -> Element {
    rsx! {
        document::Title { "Changelog · Traced" }
        section {
            p { class: "label", "Changelog" }
            h2 { "What's new" }
            for entry in changelog::parse(changelog::EN) {
                div { class: "release",
                    h3 { "v{entry.version}" small { "{entry.date}" } }
                    ul {
                        for change in entry.changes {
                            li { "{change}" }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Privacy() -> Element {
    rsx! {
        document::Title { "Privacy policy · Traced" }
        section { class: "policy",
            p { class: "label", "Privacy policy" }
            h2 { "Your laps stay on your phone" }
            p { class: "intro", "Effective 2 January 2027. Traced has no account, no analytics, no ads and no server of its own. This page covers the Traced app and tracedlaps.com." }

            h3 { "Who we are" }
            p {
                "Traced is made by Pedro Soares, who is responsible for the data described here. Questions or requests: "
                a { href: "mailto:privacy@tracedlaps.com", "privacy@tracedlaps.com" } "."
            }

            h3 { "What the app uses on your phone" }
            ul {
                li { b { "Precise location" } ", to measure speed and time laps and sectors, and to show where you are on the map. It's used while you record, including with the screen off (Android shows a notification while it does), and when you ask the map to find you." }
                li { b { "Motion sensors" } ", for the G-meter." }
                li { b { "Notifications" } ", to show that a recording is running." }
                li { b { "Files you choose" } ", when you import a track, export or restore a backup, or share a track with another app." }
            }
            p { "Your tracks, recordings, laps and settings are stored only in Traced's private storage on your phone. Uninstalling Traced deletes them. Backups you export are files you keep and control. If you've turned on Android's own backup, Android may include Traced's data in your Google account's backup; Traced can't see it." }

            h3 { "What leaves your phone" }
            p { "Traced never sends your recordings, lap times or location history anywhere. A few features fetch data from other services, which then see your IP address and the request itself:" }
            ul {
                li { b { "Map images" } " from Esri (satellite) and OpenStreetMap (streets). They see which area of the map you're looking at." }
                li { b { "Place search and street names" } " from OpenStreetMap's Nominatim. It receives what you search for, or the coordinates of the point a street name is looked up for." }
                li { b { "Align to road" } ", only when you use it: OpenStreetMap's roads, from the public Overpass server (overpass-api.de). It receives the area around the track you're aligning, not the track itself." }
                li { b { "Update checks" } ", only in the version downloaded from this website: the list of releases from GitHub and what's new from tracedlaps.com. The Google Play version leaves updates to Google Play." }
            }
            p {
                "Their privacy policies: "
                a { href: "https://www.esri.com/en-us/privacy/overview", "Esri" } ", "
                a { href: "https://osmfoundation.org/wiki/Privacy_Policy", "OpenStreetMap" } ", "
                a { href: "https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement", "GitHub" } "."
            }
            p { "If you install Traced from Google Play, Google may collect crash reports and usage statistics under your device's settings and Google's privacy policy. We see only the reports Google aggregates from them." }

            h3 { "The website" }
            p {
                "tracedlaps.com uses no cookies and no analytics. It's hosted by GitHub Pages, which logs visitors' IP addresses for security, and loads its fonts from Google Fonts, which sees your IP address. See "
                a { href: "https://policies.google.com/privacy", "Google's privacy policy" } "."
            }

            h3 { "Your rights" }
            p { "We hold no personal data about you: everything Traced keeps is on your phone, where you can delete it. You still have the right to ask what we hold, and to complain to your data protection authority. Write to privacy@tracedlaps.com." }

            h3 { "Children" }
            p { "Traced isn't aimed at children under 13." }

            h3 { "Changes" }
            p { "If this policy changes, the new version will be posted here with a new effective date." }
        }
    }
}

#[component]
fn Terms() -> Element {
    rsx! {
        document::Title { "Terms of use · Traced" }
        section { class: "policy",
            p { class: "label", "Terms of use" }
            h2 { "Track use only" }
            p { class: "intro", "Effective 11 October 2026. These terms cover the Traced app. By using it, you accept them." }

            h3 { "Where to use Traced" }
            p { "Traced is made for race tracks, karting circuits and other closed areas where timed driving is allowed. Never use it to time yourself, or race anyone, on public roads. Obey traffic laws and the rules of the track, and keep your eyes on the road, not the phone: set it up before you drive and mount it securely." }

            h3 { "Your responsibility" }
            p { "You alone are responsible for how and where you use Traced, and for your safety and that of others. To the fullest extent the law allows, its makers accept no liability for misuse of the app, or for any accident, injury, damage, fine or loss that follows from using it." }

            h3 { "No warranty" }
            p {
                "Traced is free software under the "
                a { href: "{SOURCE}/blob/main/LICENSE", "GNU GPL" }
                ", provided as is, without warranty of any kind. Times, speeds and G-forces come from your phone's GPS and sensors and can be inaccurate. Don't rely on them for safety, or where an official time is required."
            }

            h3 { "Contact and changes" }
            p {
                "Questions: "
                a { href: SUPPORT, "support@tracedlaps.com" }
                ". If these terms change, the new version will be posted here with a new effective date."
            }
        }
    }
}

#[component]
fn Join() -> Element {
    rsx! {
        a { class: "apk", href: JOIN,
            svg { view_box: "0 0 24 24", path { d: "M3 6h18v12H3zM3 6l9 7 9-7" } }
            span { "Join the beta" small { "Email us · Google Play · Android 8.0+" } }
        }
    }
}

#[component]
fn Logo() -> Element {
    rsx! {
        img { src: ICON, alt: "" }
    }
}
