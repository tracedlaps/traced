//! The headless scenes: each screen's, and the theme's. Light or dark is `--theme`, the language `LANG`.

use std::sync::LazyLock;

use rune::TextEdit;

use crate::{screens::*, state::State};

pub type Scene = (&'static str, fn(&mut State));

const THEME: &[Scene] = &[("theme", |s| s.gallery = Some(TextEdit::new("Mondercange")))];

pub fn all() -> &'static [Scene] {
    static ALL: LazyLock<Vec<Scene>> = LazyLock::new(|| {
        [
            THEME,
            shell::SCENES,
            guide::SCENES,
            speed::SCENES,
            tracks::SCENES,
            live::SCENES,
            editor::SCENES,
            import::SCENES,
            capture::SCENES,
            history::SCENES,
            saved_results::SCENES,
            results::SCENES,
            report::SCENES,
            lap_chart::SCENES,
            laps::SCENES,
            settings::SCENES,
            backup::SCENES,
            updates::SCENES,
            share::SCENES,
            onboarding::SCENES,
        ]
        .concat()
    });
    &ALL
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::{prefs::Language, test};

    #[test]
    fn every_scene_lays_out_in_both_themes_and_languages() {
        assert_eq!(all().iter().map(|(n, _)| n).collect::<BTreeSet<_>>().len(), all().len(), "names are unique");
        test::each(all(), |(name, scene)| {
            for (dark, language) in [(true, Language::English), (false, Language::Portuguese)] {
                for size in [(360.0, 640.0), (412.0, 915.0)] {
                    let mut rt = test::app_at(size, dark);
                    scene(&mut rt.state);
                    rt.state.language = language;
                    rt.frame(0.0);
                    assert!(rt.elements().len() > 1, "{name}: nothing shown");
                }
            }
        });
    }
}
