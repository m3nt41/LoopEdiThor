use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    thread,
};

use crate::session::{EXTENSION, Session};

pub(crate) enum Event {
    SavePath(PathBuf),
    Saved(PathBuf),
    Loaded(PathBuf, Arc<Session>),
    Cancelled,
    Error(String),
}

pub(crate) fn save_path(name: String) -> Receiver<Event> {
    #[cfg(windows)]
    return run(move || {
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
        let chosen = dialog()
            .set_file_name(format!(
                "{}.{}",
                name.trim().trim_end_matches('.'),
                EXTENSION
            ))
            .save_file();
        chosen.map_or(Event::Cancelled, |path| {
            Event::SavePath(with_extension(path))
        })
    });
    #[cfg(not(windows))]
    {
        let _ = name;
        run(|| Event::Error("El diálogo nativo de sesiones está disponible en Windows.".into()))
    }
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
fn with_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension(EXTENSION);
    }
    path
}
