//! Saves all messages to a file and adds those of another phone.

use crate::ui::{AppWindow, Backend, BackupFile, BackupState, Notice};
use crate::{bus, data_dir, model, run_action, when};
use chrono::{DateTime, Local};
use mobil_core::{files, history, sms_backup};
use slint::ComponentHandle;
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};

use crate::bus::ServiceError;

/// Messages in one D-Bus call
const BATCH: usize = 1000;

fn documents() -> Option<PathBuf> {
    files::user_folder("DOCUMENTS", "Documents")
}

fn failed(error: &io::Error) -> ServiceError {
    ServiceError::Failed(error.to_string())
}

/// Returns how many messages were saved, and the name of the file.
fn save() -> io::Result<(usize, String)> {
    let missing = || io::Error::from(io::ErrorKind::NotFound);
    let messages = history::messages(&data_dir().ok_or_else(missing)?)?;
    let mut content = Vec::new();
    sms_backup::write(&mut content, &messages)?;
    let name = Local::now().format("sms-%Y%m%d-%H%M%S.xml").to_string();
    files::replace(&documents().ok_or_else(missing)?, &name, &content)?;
    Ok((messages.len(), name))
}

/// Returns how many messages were new.
fn import(path: &Path) -> Result<u32, ServiceError> {
    let file = File::open(path).map_err(|error| failed(&error))?;
    let messages = sms_backup::read(BufReader::new(file)).map_err(|error| failed(&error))?;
    let mut added = 0;
    for batch in messages.chunks(BATCH) {
        let batch: Vec<_> = batch
            .iter()
            .map(|m| {
                (
                    m.time,
                    m.outgoing,
                    m.read,
                    m.number.as_str(),
                    m.text.as_str(),
                )
            })
            .collect();
        added += bus::import_messages(&batch)?;
    }
    Ok(added)
}

fn show_files(app: &AppWindow, turkish: bool) {
    let folders: Vec<PathBuf> = documents()
        .into_iter()
        .chain(files::user_folder("DOWNLOAD", "Downloads"))
        .collect();
    let now = Local::now();
    let entries = sms_backup::find(&folders)
        .into_iter()
        .map(|(path, time)| BackupFile {
            name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .as_ref()
                .into(),
            path: path.to_string_lossy().as_ref().into(),
            time: when::day(&DateTime::<Local>::from(time), &now, turkish).into(),
        })
        .collect();
    app.global::<Backend>().set_backups(model(entries));
}

fn show_outcome(app: &AppWindow, state: BackupState, count: usize) {
    let backend = app.global::<Backend>();
    backend.set_backup_count(i32::try_from(count).unwrap_or(i32::MAX));
    backend.set_backup_state(state);
}

pub(crate) fn connect(app: &AppWindow, turkish: bool) {
    let backend = app.global::<Backend>();
    let weak = app.as_weak();
    backend.on_look_for_backups(move || {
        if let Some(app) = weak.upgrade() {
            show_files(&app, turkish);
        }
    });
    let weak = app.as_weak();
    backend.on_save_messages(move || {
        run_action(
            &weak,
            Notice::SaveFailed,
            || save().map_err(|error| failed(&error)),
            move |app, (count, name)| {
                app.global::<Backend>().set_backup_file(name.into());
                show_outcome(app, BackupState::Saved, count);
                show_files(app, turkish);
            },
        );
    });
    let weak = app.as_weak();
    backend.on_import_messages(move |path| {
        let path = PathBuf::from(path.as_str());
        run_action(
            &weak,
            Notice::ImportFailed,
            move || import(&path),
            |app, added| {
                let added = usize::try_from(added).unwrap_or(usize::MAX);
                show_outcome(app, BackupState::Imported, added);
            },
        );
    });
}
