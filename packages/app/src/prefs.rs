//! The user's preferences, kept in the store's settings under the old app's keys and values.

use crate::{i18n, state::State, storage::Storage};

/// A preference with a few named options, the first being the default.
pub trait Choice: Copy + PartialEq + 'static {
    /// Its settings key, also its heading's and its labels' translation key.
    const KEY: &'static str;
    const OPTIONS: &'static [(Self, &'static str)];

    /// Where `State` holds it; change it with `State::choose`, which saves it too.
    fn field(s: &mut State) -> &mut Self;
    fn of(s: &State) -> Self;

    fn load(storage: &Storage) -> Self {
        let saved = storage.setting(Self::KEY);
        Self::OPTIONS.iter().find(|(_, v)| saved.as_deref() == Some(*v)).unwrap_or(&Self::OPTIONS[0]).0
    }

    fn value(self) -> &'static str {
        Self::OPTIONS.iter().find(|(o, _)| *o == self).expect("every option is listed").1
    }

    fn save(self, storage: &Storage) {
        storage.put_setting(Self::KEY, self.value());
    }

    fn label(self) -> String {
        i18n::tr(&format!("{}-{}", Self::KEY, self.value()))
    }
}

/// An enum that's a `Choice`: `Name { Variant = "stored value" } "key" in state_field`.
macro_rules! choice {
    ($(#[$doc:meta])* $name:ident { $($variant:ident = $value:literal),+ } $key:literal in $field:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $name { $($variant),+ }

        impl $crate::prefs::Choice for $name {
            const KEY: &'static str = $key;
            const OPTIONS: &'static [(Self, &'static str)] = &[$((Self::$variant, $value)),+];

            fn field(s: &mut $crate::state::State) -> &mut Self {
                &mut s.$field
            }

            fn of(s: &$crate::state::State) -> Self {
                s.$field
            }
        }
    };
}
pub(crate) use choice;

choice!(Theme { System = "system", Light = "light", Dark = "dark" } "theme" in theme);
choice!(Language { System = "system", English = "en", Portuguese = "pt" } "language" in language);
choice!(
    /// The live map: following the dot, or the whole track.
    MapView { Follow = "follow", Overview = "overview" } "live-map" in live_map
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_reload() {
        let storage = Storage::memory();
        let mut s = State::new(storage.clone());
        assert_eq!((s.theme, s.language, s.live_map), (Theme::System, Language::System, MapView::Follow));
        s.choose(Theme::Dark);
        s.choose(MapView::Overview);
        assert_eq!(storage.setting("theme").as_deref(), Some("dark"));
        assert_eq!(State::new(storage).live_map, MapView::Overview);
    }

    #[test]
    fn every_option_is_labelled() {
        for (option, _) in Theme::OPTIONS {
            assert!(!option.label().is_empty());
        }
        assert_eq!(MapView::Follow.label(), "Follow me");
        assert_eq!(Language::Portuguese.label(), "Português");
    }
}
