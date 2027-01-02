//! Translations (`packages/ui/i18n`, built by `build.rs`): `t!("key", name: value)`, checked at build time.

use std::cell::RefCell;

use chrono::{DateTime, Local, Utc};
use rune_i18n::{Arg, I18n, Key};

use crate::prefs::{Choice, Language};

mod catalog {
    include!(concat!(env!("OUT_DIR"), "/i18n.rs"));
}
pub use catalog::KEYS;

thread_local! {
    /// The tag dates are formatted for on the UI thread, with its region when it's the device's.
    static DATE_TAG: RefCell<String> = RefCell::default();
}

/// The catalog. Tests get one per thread, so they can switch language side by side.
pub fn with<R>(f: impl FnOnce(&I18n) -> R) -> R {
    #[cfg(not(test))]
    {
        static I18N: I18n = I18n::new(&catalog::CATALOG);
        f(&I18N)
    }
    #[cfg(test)]
    {
        thread_local!(static I18N: I18n = const { I18n::new(&catalog::CATALOG) });
        I18N.with(f)
    }
}

/// Switches to the chosen language, or the first of the `system`'s that is translated (else English).
pub fn apply<S: AsRef<str>>(chosen: Language, system: &[S]) {
    let system: Vec<&str> = system.iter().map(AsRef::as_ref).collect();
    let tags = match chosen {
        Language::System => system,
        l => vec![l.value()],
    };
    with(|i| i.set_locale(i.negotiate(tags.iter().copied())));
    DATE_TAG.set(tags.first().unwrap_or(&"en").to_string());
}

/// The language in use: `en` or `pt`.
pub fn lang() -> &'static str {
    with(|i| i.locales()[i.locale()].tag())
}

/// What `t!` takes: counts choose plurals, text is put in as it is.
pub trait Value {
    fn arg(&self) -> Arg<'_>;
}
impl Value for usize {
    fn arg(&self) -> Arg<'_> {
        Arg::Plural(*self as u64)
    }
}
impl Value for u32 {
    fn arg(&self) -> Arg<'_> {
        Arg::Plural((*self).into())
    }
}
impl Value for str {
    fn arg(&self) -> Arg<'_> {
        Arg::Text(self)
    }
}
impl Value for String {
    fn arg(&self) -> Arg<'_> {
        Arg::Text(self)
    }
}
impl<T: Value + ?Sized> Value for &T {
    fn arg(&self) -> Arg<'_> {
        (**self).arg()
    }
}

#[doc(hidden)]
pub fn format(key: Key, args: &[(&str, Arg<'_>)]) -> String {
    with(|i| i.format_args(key, args))
}

/// A key built at run time, e.g. a preference's `{KEY}-{value}`. Panics if there's none.
pub fn tr(key: &str) -> String {
    format(Key::named(KEYS, key), &[])
}

/// `at` in local time, `fmt` as chrono's, month and day names in the chosen language.
pub fn local_date(at: DateTime<Utc>, fmt: &str) -> String {
    let tag = DATE_TAG.with_borrow(|t| t.replace('-', "_"));
    let locale = chrono::Locale::try_from(&*tag).unwrap_or(match lang() {
        "pt" => chrono::Locale::pt_PT,
        _ => chrono::Locale::en_US,
    });
    at.with_timezone(&Local).format_localized(fmt, locale).to_string()
}

/// `t!("lap-n", n: 3)`.
#[macro_export]
macro_rules! t {
    ($key:literal $(, $arg:ident: $v:expr)* $(,)?) => {{
        const K: rune_i18n::Key = rune_i18n::Key::named($crate::i18n::KEYS, $key);
        $crate::i18n::format(K, &[$((stringify!($arg), $crate::i18n::Value::arg(&$v))),*])
    }};
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs};

    use chrono::TimeZone;

    use super::*;

    #[test]
    fn both_languages_have_every_key() {
        let keys = |lang| {
            let ftl = fs::read_to_string(format!("{}/../ui/i18n/{lang}.ftl", env!("CARGO_MANIFEST_DIR"))).unwrap();
            ftl.lines()
                .filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase()))
                .filter_map(|l| l.split_once(" =").map(|(k, _)| k.to_string()))
                .collect::<BTreeSet<_>>()
        };
        let (en, pt) = (keys("en"), keys("pt"));
        assert_eq!(en.symmetric_difference(&pt).collect::<Vec<_>>(), Vec::<&String>::new());
        assert_eq!(en.len(), KEYS.len());
    }

    #[test]
    fn follows_the_choice_then_the_system() {
        apply(Language::System, &["pt-PT", "en"]);
        assert_eq!((t!("stop"), lang()), ("Parar".into(), "pt"));
        assert_eq!(t!("sector-count", count: 1usize), "1 setor");
        assert_eq!(t!("sector-count", count: 3usize), "3 setores");
        apply(Language::English, &["pt-PT"]);
        assert_eq!(t!("lap-n", n: 2usize), "Lap 2");
        assert_eq!(t!("delete-warning", count: 0usize), "Deletes the track.");
        apply(Language::System, &["de-DE"]);
        assert_eq!(lang(), "en");
    }

    #[test]
    fn dates_are_in_the_language() {
        apply::<&str>(Language::Portuguese, &[]);
        let day = Utc.with_ymd_and_hms(2026, 1, 7, 12, 0, 0).unwrap();
        assert_eq!(local_date(day, "%B"), "janeiro");
    }
}
