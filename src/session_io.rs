use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread,
};

use crate::{
    audio::MasterTake,
    mp3,
    session::{EXTENSION, Session},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mp3Source {
    Mix,
    Master,
}

pub(crate) enum Event {
    SavePath(PathBuf),
    Saved(PathBuf),
    Loaded(PathBuf, Arc<Session>),
    Mp3Path(PathBuf, Mp3Source),
    Mp3Saved(Mp3Source),
    Cancelled,
    Error(String),
}

pub(crate) fn save_path(name: String) -> Receiver<Event> {
    #[cfg(windows)]
    return run(move || {
        choose_save_path(dialog(), &name, EXTENSION).map_or(Event::Cancelled, Event::SavePath)
    });
    #[cfg(not(windows))]
    {
        let _ = name;
        run(|| Event::Error("El diálogo nativo de sesiones está disponible en Windows.".into()))
    }
}

pub(crate) fn mp3_path(name: String, source: Mp3Source) -> Receiver<Event> {
    #[cfg(windows)]
    return run(move || {
        let dialog = rfd::FileDialog::new().add_filter("Audio MP3", &["mp3"]);
        match choose_save_path(dialog, &name, "mp3") {
            Some(path)
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("mp3")) =>
            {
                Event::Mp3Path(path, source)
            }
            Some(_) => Event::Error("Elige un nombre con extensión .mp3.".into()),
            None => Event::Cancelled,
        }
    });
    #[cfg(not(windows))]
    {
        let _ = (name, source);
        run(|| Event::Error("El diálogo nativo de exportación está disponible en Windows.".into()))
    }
}

pub(crate) fn export_mix(path: PathBuf, session: Arc<Session>) -> Receiver<Event> {
    run(move || match mp3::mix(&path, &session) {
        Ok(()) => Event::Mp3Saved(Mp3Source::Mix),
        Err(error) => Event::Error(format!("No se pudo exportar la mezcla. {error}")),
    })
}

pub(crate) fn export_master(path: PathBuf, take: Arc<MasterTake>) -> Receiver<Event> {
    run(move || match mp3::master(&path, &take) {
        Ok(()) => Event::Mp3Saved(Mp3Source::Master),
        Err(error) => Event::Error(format!("No se pudo exportar la grabación general. {error}")),
    })
}

pub(crate) fn open() -> Receiver<Event> {
    #[cfg(windows)]
    return run(|| match dialog().pick_file() {
        Some(path) => load(&path)
            .unwrap_or_else(|error| Event::Error(format!("No se pudo abrir la sesión. {error}"))),
        None => Event::Cancelled,
    });
    #[cfg(not(windows))]
    run(|| Event::Error("El diálogo nativo de sesiones está disponible en Windows.".into()))
}

pub(crate) fn save(path: PathBuf, session: Arc<Session>) -> Receiver<Event> {
    run(move || match session.save(&path) {
        Ok(()) => Event::Saved(path),
        Err(error) => Event::Error(format!("No se pudo guardar la sesión. {error}")),
    })
}

fn run(job: impl FnOnce() -> Event + Send + 'static) -> Receiver<Event> {
    let (sender, receiver) = mpsc::channel();
    let fallback = sender.clone();
    if let Err(error) = thread::Builder::new()
        .name("loopedithor-sesion".into())
        .spawn(move || {
            let _ = sender.send(job());
        })
    {
        let _ = fallback.send(Event::Error(format!(
            "No se pudo iniciar la tarea de sesión. {error}"
        )));
    }
    receiver
}

#[cfg(windows)]
fn load(path: &Path) -> Result<Event, Box<dyn std::error::Error + Send + Sync>> {
    Ok(Event::Loaded(
        path.to_path_buf(),
        Arc::new(Session::load(path)?),
    ))
}

#[cfg(windows)]
fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Sesión de LoopEdiThor", &[EXTENSION])
}

#[cfg(windows)]
fn choose_save_path(dialog: rfd::FileDialog, name: &str, extension: &str) -> Option<PathBuf> {
    let name: String = name
        .chars()
        .map(|ch| {
            if "\\/:*?\"<>|".contains(ch) || ch.is_control() {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let suggested = format!("{}.{}", name.trim().trim_end_matches('.'), extension);
    let mut path = dialog.set_file_name(suggested).save_file()?;
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    Some(path)
}
