//! Within Settings: export everything (tracks, recordings, settings) to a file, or replace everything with one.

use rune::{Cx, El, col};

use crate::{
    bg, i18n,
    platform::{self, PickedFile},
    scenes::Scene,
    state::{Route, State},
    theme::{SMALL_GAP, theme},
    widgets::{Kind, Press, button, error, h2, note, section},
};

#[derive(Default)]
pub struct Ui {
    /// The restore warning is up.
    confirm: bool,
    /// Exporting or restoring.
    busy: bool,
    /// How the last one went: a message's key, or the error.
    status: Option<Result<&'static str, String>>,
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (p, ui) = (theme(s, cx), &s.backup);
    // Restoring would pull a running recording's row out from under it.
    let can_restore = !ui.busy && !s.recorder.busy();
    let secondary = |label| button(p, Kind::Secondary, label);
    let restore = if ui.confirm {
        vec![
            error(p, t!("restore-warning")),
            button(p, Kind::Stop, t!("restore-choose")).press_if(can_restore, choose),
            secondary(t!("cancel")).press_if(true, |s: &mut State| s.backup.confirm = false),
        ]
    } else {
        vec![secondary(t!("restore-backup")).press_if(can_restore, |s: &mut State| s.backup.confirm = true)]
    };
    section(p)
        .child(h2(p, t!("backup")))
        .child(note(p, t!("backup-note")))
        .child(secondary(t!("export-backup")).press_if(!ui.busy, export))
        // A column of its own, so that what comes after keeps its place.
        .child(col().gap(SMALL_GAP).children(restore))
        .children(ui.status.as_ref().map(|status| match status {
            Ok(done) => note(p, i18n::tr(done)),
            Err(e) => error(p, t!("backup-failed", error: e)),
        }))
}

fn export(s: &mut State) {
    s.backup.busy = true;
    bg::run(s.storage.clone().export_backup(), |s, saved| done(s, saved, "backup-saved"));
}

fn choose(s: &mut State) {
    (s.backup.confirm, s.backup.busy) = (false, true);
    bg::run(platform::pick_file(), |s, picked| match picked {
        Ok(Some(file)) => restore(s, file),
        picked => done(s, picked.map(|_| false), "backup-restored"),
    });
}

/// Replaces everything with the backup in `file`, unless something started running while it was being chosen.
fn restore(s: &mut State, file: PickedFile) {
    if s.recorder.busy() {
        s.backup.busy = false;
        return;
    }
    let storage = s.storage.clone();
    let work = async move { storage.restore(&file.path).map(|()| true).map_err(|e| format!("{}: {e}", file.name)) };
    bg::run(work, |s, restored| {
        if restored.is_ok() {
            s.reload();
        }
        done(s, restored, "backup-restored");
    });
}

/// `Ok(false)`: cancelled, which says nothing.
fn done(s: &mut State, result: Result<bool, String>, message: &'static str) {
    s.backup.busy = false;
    match result {
        Ok(true) => s.backup.status = Some(Ok(message)),
        Ok(false) => {}
        Err(e) => s.backup.status = Some(Err(e)),
    }
}

pub const SCENES: &[Scene] = &[
    ("backup-warning", |s| {
        s.show(Route::Settings);
        s.backup.confirm = true;
    }),
    ("backup-restored", |s| {
        s.show(Route::Settings);
        s.backup.status = Some(Ok("backup-restored"));
    }),
    ("backup-failed", |s| {
        s.show(Route::Settings);
        s.backup.status = Some(Err("notes.txt: not a Traced backup".into()));
    }),
    ("backup-recording", |s| {
        super::live::timed(s);
        s.show(Route::Settings);
    }),
];

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use rune::Runtime;

    use super::*;
    use crate::{
        prefs::{Language, Theme},
        test,
        units::Units,
    };

    fn settings() -> Runtime<State> {
        let mut rt = test::app_at((412.0, 2400.0), true);
        rt.state.show(Route::Settings);
        rt.frame(0.0);
        rt
    }

    fn shows(rt: &Runtime<State>, what: &str) -> bool {
        rt.elements().iter().any(|e| e.text.as_ref().or(e.label.as_ref()).is_some_and(|t| t.contains(what)))
    }

    fn file(name: &str) -> PickedFile {
        let dir = std::env::temp_dir().join(format!("traced-backup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        PickedFile { name: name.into(), path: dir.join(name) }
    }

    #[test]
    fn a_restore_replaces_everything_and_applies_it() {
        let mut from = settings();
        from.state.set_onboarded(true);
        from.state.choose(Units::Imperial);
        from.state.choose(Theme::Light);
        from.state.choose(Language::Portuguese);
        from.state.storage.delete_track(uuid::Uuid::from_u128(1)).unwrap();
        let backup = file("backup.db");
        from.state.storage.export(&backup.path).unwrap();

        let mut rt = settings();
        restore(&mut rt.state, backup.clone());
        test::until(&mut rt, |s| s.backup.status.is_some());
        let s = &rt.state;
        assert_eq!((s.units, s.theme, s.saved_tracks.len()), (Units::Imperial, Theme::Light, 1));
        assert!(shows(&rt, "Cópia restaurada."), "in the backup's language");
        fs::remove_file(backup.path).unwrap();
    }

    #[test]
    fn a_file_that_is_no_backup_changes_nothing() {
        let notes = file("notes.txt");
        fs::write(&notes.path, "karting on Sunday").unwrap();
        let mut rt = settings();
        restore(&mut rt.state, notes.clone());
        test::until(&mut rt, |s| s.backup.status.is_some());
        assert!(shows(&rt, "Backup failed: notes.txt: "));
        assert_eq!(rt.state.saved_tracks.len(), 2);
        fs::remove_file(notes.path).unwrap();
    }

    #[test]
    fn the_warning_comes_before_the_file_and_cancels() {
        let mut rt = settings();
        rt.click_by_role("button", "Restore backup");
        assert!(rt.state.backup.confirm && shows(&rt, "Restoring replaces"));
        rt.click_by_role("button", "Cancel");
        assert!(!rt.state.backup.confirm);
    }

    #[test]
    fn restore_is_refused_while_anything_runs() {
        let mut rt = settings();
        SCENES[3].1(&mut rt.state);
        rt.invalidate();
        rt.frame(1.0);
        let disabled = |rt: &Runtime<State>, label: &str| rt.elements().iter().any(|e| e.label.as_deref() == Some(label) && e.disabled);
        assert!(disabled(&rt, "Restore backup") && !disabled(&rt, "Export backup"));
        rt.state.backup.confirm = true;
        rt.state.backup.busy = false;
        rt.invalidate();
        rt.frame(1.1);
        assert!(disabled(&rt, "Choose backup and replace"));
        // Started while the file was being chosen: the store stays as it is.
        let backup = file("running.db");
        rt.state.storage.export(&backup.path).unwrap();
        rt.state.storage.delete_track(uuid::Uuid::from_u128(1)).unwrap();
        rt.state.backup.busy = true;
        restore(&mut rt.state, backup.clone());
        assert!(!rt.state.backup.busy);
        assert_eq!(rt.state.storage.tracks().len(), 1);
        fs::remove_file(PathBuf::from(&backup.path)).unwrap();
    }

    #[test]
    fn a_cancelled_dialog_says_nothing_and_buttons_wait_for_it() {
        let mut rt = settings();
        rt.state.backup.busy = true;
        rt.invalidate();
        rt.frame(1.0);
        let disabled = rt.elements().into_iter().filter(|e| e.disabled).filter_map(|e| e.label).collect::<Vec<_>>();
        assert!(disabled.iter().any(|l| l == "Export backup") && disabled.iter().any(|l| l == "Restore backup"), "{disabled:?}");
        done(&mut rt.state, Ok(false), "backup-saved");
        assert!(!rt.state.backup.busy && rt.state.backup.status.is_none());
        done(&mut rt.state, Ok(true), "backup-saved");
        rt.invalidate();
        rt.frame(1.1);
        assert!(shows(&rt, "Backup saved."));
    }
}
