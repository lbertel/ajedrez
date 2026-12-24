//! Abrir y guardar archivos PGN con el diálogo del portal xdg.
//!
//! El diálogo bloquea hasta que se cierra, así que va en un hilo aparte junto con la
//! lectura o la escritura; la interfaz recoge el resultado con `poll`.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError, channel},
    thread,
};

use eframe::egui;
use rfd::FileDialog;

use crate::pgn::{self, Entry, Loaded, ReadError};

/// De dónde sale una lista de partidas.
pub enum Source {
    File(PathBuf),
    Text(String),
}

impl Source {
    fn open(&self) -> io::Result<Box<dyn Read + '_>> {
        Ok(match self {
            Source::File(path) => Box::new(File::open(path)?),
            Source::Text(text) => Box::new(text.as_bytes()),
        })
    }

    pub fn list(&self) -> io::Result<Vec<Entry>> {
        pgn::list_games(self.open()?)
    }

    pub fn read(&self, index: usize) -> Result<Loaded, ReadError> {
        pgn::read_game(self.open().map_err(ReadError::Io)?, index)
    }
}

pub enum FileEvent {
    Opened(Source, Vec<Entry>),
    Saved(PathBuf),
    ReadFailed(io::Error),
    WriteFailed(io::Error),
    /// El destino tiene varias partidas y guardar una las borraría.
    ManyGames,
    /// Se ha cerrado el diálogo sin elegir nada.
    Cancelled,
}

#[derive(Default)]
pub struct Files {
    pending: Option<Receiver<FileEvent>>,
}

impl Files {
    /// Hay un diálogo abierto.
    pub fn is_busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn open(&mut self, title: String, ctx: &egui::Context) {
        self.run(ctx, move || {
            let path = dialog(title).pick_file()?;
            let source = Source::File(path);
            Some(match source.list() {
                Ok(entries) => FileEvent::Opened(source, entries),
                Err(err) => FileEvent::ReadFailed(err),
            })
        });
    }

    pub fn save(&mut self, title: String, name: String, text: String, ctx: &egui::Context) {
        self.run(ctx, move || {
            let mut path = dialog(title).set_file_name(name).save_file()?;
            if path.extension().is_none() {
                path.set_extension("pgn");
            }
            Some(write(&path, &text))
        });
    }

    fn run(
        &mut self,
        ctx: &egui::Context,
        task: impl FnOnce() -> Option<FileEvent> + Send + 'static,
    ) {
        if self.is_busy() {
            return;
        }
        let (sender, receiver) = channel();
        let ctx = ctx.clone();
        self.pending = Some(receiver);
        thread::spawn(move || {
            if let Some(event) = task() {
                let _ = sender.send(event);
            }
            // Si se cancela no se envía nada: `poll` ve el canal cerrado.
            drop(sender);
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Option<FileEvent> {
        match self.pending.as_ref()?.try_recv() {
            Ok(event) => {
                self.pending = None;
                Some(event)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.pending = None;
                Some(FileEvent::Cancelled)
            }
        }
    }
}

fn dialog(title: String) -> FileDialog {
    FileDialog::new()
        .set_title(title)
        .add_filter("PGN", &["pgn", "PGN"])
}

fn write(path: &Path, text: &str) -> FileEvent {
    // El selector puede haber creado el archivo con otro texto: solo cuentan las
    // partidas con cabeceras.
    let games = File::open(path)
        .and_then(pgn::list_games)
        .map_or(0, |entries| entries.iter().filter(|e| e.has_tags).count());
    if games > 1 {
        return FileEvent::ManyGames;
    }
    match fs::write(path, text) {
        Ok(()) => FileEvent::Saved(path.to_owned()),
        Err(err) => FileEvent::WriteFailed(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_overwrite_a_collection() {
        let path = std::env::temp_dir().join(format!("ajedrez-{}.pgn", std::process::id()));
        let one = "[White \"A\"]\n\n1. e4 *\n";
        assert!(matches!(write(&path, one), FileEvent::Saved(_)));
        assert!(matches!(write(&path, one), FileEvent::Saved(_)));
        let many = one.repeat(2);
        fs::write(&path, &many).unwrap();
        assert!(matches!(write(&path, one), FileEvent::ManyGames));
        assert_eq!(fs::read_to_string(&path).unwrap(), many);
        fs::remove_file(path).unwrap();
    }
}
