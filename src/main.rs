mod analysis;
mod board;
mod config;
mod engine;
mod files;
mod game;
mod i18n;
mod moves;
mod pgn;

use std::sync::Arc;

use eframe::egui::{
    self, Align, FontData, FontDefinitions, FontFamily, Key, KeyboardShortcut, Modifiers,
    TextStyle, ViewportBuilder, ViewportCommand,
};
use fluent_bundle::FluentValue;
use shakmaty::Color;

use analysis::AnalysisView;
use board::BoardView;
use config::Config;
use files::{FileEvent, Files, Source};
use game::{Game, NodeId, ROOT, Status};
use i18n::I18n;
use moves::MovesView;
use pgn::{Entry, ReadError};

const UNDO: [KeyboardShortcut; 2] = [
    KeyboardShortcut::new(Modifiers::NONE, Key::ArrowLeft),
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Z),
];
// Ctrl+Mayús+Z se comprueba antes que Ctrl+Z, que también coincidiría.
const REDO: [KeyboardShortcut; 3] = [
    KeyboardShortcut::new(Modifiers::NONE, Key::ArrowRight),
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z),
    KeyboardShortcut::new(Modifiers::COMMAND, Key::Y),
];

const START: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Home);
const END: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::End);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);

fn main() -> eframe::Result {
    let config = Config::load();
    let i18n = I18n::from_system(config.language.as_deref());
    let title = i18n.tr("app-title");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ajedrez")
            .with_inner_size([1000.0, 800.0])
            .with_min_inner_size([560.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            Ok(Box::new(App::new(config, i18n)))
        }),
    )
}

/// DejaVu Sans para todo: incluye las figuras de ajedrez y los alfabetos latino,
/// griego y cirílico. No se usa el feature `default_fonts` de egui.
fn fonts() -> FontDefinitions {
    const NAME: &str = "DejaVuSans";
    let mut fonts = FontDefinitions::empty();
    let data = FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf"));
    fonts.font_data.insert(NAME.to_owned(), Arc::new(data));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![NAME.to_owned()]);
    }
    fonts
}

struct App {
    game: Game,
    board: BoardView,
    analysis: AnalysisView,
    moves: MovesView,
    files: Files,
    /// Partidas entre las que elegir cuando hay varias.
    choice: Option<(Source, Vec<Entry>)>,
    notice: Option<Notice>,
    config: Config,
    i18n: I18n,
}

/// Aviso de la barra de estado; se quita al hacer otra cosa.
struct Notice {
    text: String,
    is_error: bool,
}

impl App {
    fn new(config: Config, i18n: I18n) -> Self {
        Self {
            game: Game::new(),
            board: BoardView::default(),
            analysis: AnalysisView::default(),
            moves: MovesView::default(),
            files: Files::default(),
            choice: None,
            notice: None,
            config,
            i18n,
        }
    }

    fn set_game(&mut self, game: Game) {
        self.game = game;
        self.board.reset();
        self.moves = MovesView::default();
        self.notice = None;
    }

    fn undo(&mut self) {
        self.game.undo();
        self.board.reset();
    }

    fn redo(&mut self) {
        self.game.redo();
        self.board.reset();
    }

    fn go_to(&mut self, node: NodeId) {
        self.game.go_to(node);
        self.board.reset();
    }

    fn error(&mut self, key: &str, args: &[(&str, FluentValue)]) {
        self.notice = Some(Notice {
            text: self.i18n.tr_with(key, args),
            is_error: true,
        });
    }

    fn open_file(&mut self, ctx: &egui::Context) {
        self.files.open(self.i18n.tr("action-open"), ctx);
    }

    fn save_file(&mut self, ctx: &egui::Context) {
        let title = self.i18n.tr("action-save");
        let text = pgn::write_game(&self.game);
        self.files.save(title, file_name(&self.game), text, ctx);
    }

    fn poll_files(&mut self) {
        match self.files.poll() {
            Some(FileEvent::Opened(source, entries)) => {
                self.choose_game(source, entries, "error-no-games");
            }
            Some(FileEvent::Saved(path)) => {
                let path = path.display().to_string();
                self.notice = Some(Notice {
                    text: self.i18n.tr_with("notice-saved", &[("path", path.into())]),
                    is_error: false,
                });
            }
            Some(FileEvent::ReadFailed(err)) => {
                self.error("error-read", &[("error", err.to_string().into())]);
            }
            Some(FileEvent::WriteFailed(err)) => {
                self.error("error-write", &[("error", err.to_string().into())]);
            }
            Some(FileEvent::ManyGames) => self.error("error-many-games", &[]),
            None => {}
        }
    }

    /// Carga la partida si solo hay una; si hay más, muestra la lista.
    fn choose_game(&mut self, source: Source, entries: Vec<Entry>, empty_key: &str) {
        match entries.as_slice() {
            [] => self.error(empty_key, &[]),
            [entry] => self.load_game(&source, entry.index),
            _ => self.choice = Some((source, entries)),
        }
    }

    fn load_game(&mut self, source: &Source, index: usize) {
        match source.read(index) {
            Ok(loaded) => {
                self.set_game(loaded.game);
                if let Some(san) = loaded.illegal {
                    self.error("error-illegal-move", &[("move", san.into())]);
                }
            }
            Err(ReadError::Io(err)) => {
                self.error("error-read", &[("error", err.to_string().into())]);
            }
            Err(ReadError::NoGame) => self.error("error-no-games", &[]),
            Err(ReadError::Position) => self.error("error-position", &[]),
            Err(ReadError::Variant(name)) => {
                self.error("error-variant", &[("variant", name.into())]);
            }
        }
    }

    /// Carga un FEN o un PGN pegado desde el portapapeles.
    fn paste(&mut self, text: String) {
        match pgn::parse_fen(&text) {
            Some(Ok(position)) => self.set_game(Game::from_position(position)),
            Some(Err(())) => self.error("error-position", &[]),
            None => {
                let source = Source::Text(text);
                let entries = source.list().unwrap_or_default();
                self.choose_game(source, entries, "error-paste");
            }
        }
    }

    fn choice_dialog(&mut self, ctx: &egui::Context) {
        let Some((source, entries)) = self.choice.take() else {
            return;
        };
        let mut chosen = None;
        let modal = egui::Modal::new(egui::Id::unique("games")).show(ctx, |ui| {
            ui.set_width(460.0);
            let count = [("count", entries.len().into())];
            ui.heading(self.i18n.tr_with("games-title", &count));
            let height = ui.text_style_height(&TextStyle::Button) + 4.0;
            // Solo se crean las filas visibles: puede haber miles.
            egui::ScrollArea::vertical()
                .max_height(400.0)
                .auto_shrink([false, true])
                .show_rows(ui, height, entries.len(), |ui, rows| {
                    for entry in &entries[rows] {
                        let button = egui::Button::selectable(false, &entry.label).truncate();
                        if ui
                            .add_sized([ui.available_width(), height], button)
                            .clicked()
                        {
                            chosen = Some(entry.index);
                        }
                    }
                });
            ui.button(self.i18n.tr("action-cancel")).clicked()
        });
        if let Some(index) = chosen {
            self.load_game(&source, index);
        } else if !modal.inner && !modal.should_close() {
            self.choice = Some((source, entries));
        }
    }

    fn shortcuts(&mut self, ui: &egui::Ui) {
        // Al editar un texto, las flechas, Ctrl+Z y Ctrl+V son suyos.
        if ui.text_edit_focused() || self.choice.is_some() {
            return;
        }
        let pressed = |shortcuts: &[KeyboardShortcut]| {
            ui.input_mut(|i| shortcuts.iter().any(|s| i.consume_shortcut(s)))
        };
        if pressed(&REDO) {
            self.redo();
        }
        if pressed(&UNDO) {
            self.undo();
        }
        if pressed(&[START]) {
            self.go_to(ROOT);
        }
        if pressed(&[END]) {
            self.game.go_to_end();
            self.board.reset();
        }
        if pressed(&[OPEN]) {
            self.open_file(ui.ctx());
        }
        if pressed(&[SAVE]) {
            self.save_file(ui.ctx());
        }
        let pasted = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = pasted {
            self.paste(text);
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.tr("action-new-game")).clicked() {
                self.set_game(Game::new());
            }
            ui.add_enabled_ui(!self.files.is_busy(), |ui| {
                if ui.button(self.i18n.tr("action-open")).clicked() {
                    self.open_file(ui.ctx());
                }
                if ui.button(self.i18n.tr("action-save")).clicked() {
                    self.save_file(ui.ctx());
                }
            });
            if ui.button(self.i18n.tr("action-paste")).clicked() {
                // La respuesta llega como un evento de pegado normal.
                ui.memory_mut(|m| m.stop_text_input());
                ui.send_viewport_cmd(ViewportCommand::RequestPaste);
            }
            let undo = egui::Button::new(self.i18n.tr("action-undo"));
            if ui.add_enabled(self.game.can_undo(), undo).clicked() {
                self.undo();
            }
            let redo = egui::Button::new(self.i18n.tr("action-redo"));
            if ui.add_enabled(self.game.can_redo(), redo).clicked() {
                self.redo();
            }
            if ui.button(self.i18n.tr("action-flip")).clicked() {
                self.board.flip();
            }
            let analysis = self.i18n.tr("action-analysis");
            if ui
                .selectable_label(self.analysis.is_active(), analysis)
                .clicked()
            {
                self.analysis.toggle(&self.config, ui.ctx());
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                self.language_selector(ui);
            });
        });
    }

    fn language_selector(&mut self, ui: &mut egui::Ui) {
        let mut selected = self.i18n.current();
        egui::ComboBox::from_id_salt("language")
            .selected_text(self.i18n.tr("language-name"))
            .show_ui(ui, |ui| {
                for (index, name) in self.i18n.language_names().enumerate() {
                    ui.selectable_value(&mut selected, index, name);
                }
            });
        if selected != self.i18n.current() {
            self.i18n.select(selected);
            self.config.language = Some(self.i18n.current_code());
            self.config.save();
            let title = self.i18n.tr("app-title");
            ui.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_files();
        self.shortcuts(ui);
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(self.i18n.tr(status_key(self.game.status())));
                if let Some(notice) = &self.notice {
                    let text = egui::RichText::new(&notice.text);
                    let color = ui.visuals().error_fg_color;
                    ui.separator();
                    ui.label(if notice.is_error {
                        text.color(color)
                    } else {
                        text
                    });
                }
            });
        });
        self.analysis.update(&self.game, self.config.lines);
        let panel = egui::Panel::right("side").default_size(280.0);
        panel.size_range(200.0..=480.0).show(ui, |ui| {
            if self.analysis.is_active() {
                if self.analysis.show(ui, &self.i18n, &mut self.config) {
                    self.config.save();
                    ui.request_repaint();
                }
                ui.separator();
            }
            if let Some(node) = self.moves.show(ui, &self.game) {
                self.go_to(node);
                ui.request_repaint();
            }
        });
        let overlay = self.analysis.overlay(&self.game);
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(mv) = self.board.show(ui, &self.game, &overlay) {
                self.game.play(mv);
                self.notice = None;
                // La barra y el estado ya se han dibujado con la posición anterior.
                ui.request_repaint();
            }
        });
        self.choice_dialog(ui.ctx());
    }
}

/// Nombre propuesto al guardar: `Blancas-Negras.pgn`, sin caracteres problemáticos.
fn file_name(game: &Game) -> String {
    let player = |key| game.header(key).filter(|name| !name.starts_with('?'));
    let (Some(white), Some(black)) = (player("White"), player("Black")) else {
        return "ajedrez.pgn".to_owned();
    };
    let name = format!("{white}-{black}").replace(|c: char| !c.is_alphanumeric() && c != '-', "_");
    format!("{name}.pgn")
}

fn status_key(status: Status) -> &'static str {
    match status {
        Status::ToMove { turn, check } => match (turn, check) {
            (Color::White, false) => "status-white-to-move",
            (Color::Black, false) => "status-black-to-move",
            (Color::White, true) => "status-white-in-check",
            (Color::Black, true) => "status-black-in-check",
        },
        Status::Checkmate {
            winner: Color::White,
        } => "status-white-wins",
        Status::Checkmate {
            winner: Color::Black,
        } => "status-black-wins",
        Status::Stalemate => "status-stalemate",
        Status::InsufficientMaterial => "status-insufficient-material",
        Status::ThreefoldRepetition => "status-threefold-repetition",
        Status::FiftyMoves => "status-fifty-moves",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::new(Config::default(), I18n::from_system(Some("en")))
    }

    #[test]
    fn paste_fen_pgn_and_garbage() {
        let mut app = app();
        app.paste(" 4k3/8/8/8/8/8/8/4K2R w K - 0 1\n".to_owned());
        assert_eq!(app.game.moves_from(shakmaty::Square::H1).len(), 9);

        app.paste("1. e4 e5 2. Nf3 *".to_owned());
        assert!(app.notice.is_none() && app.game.can_redo());

        app.paste("hola".to_owned());
        assert!(app.notice.as_ref().is_some_and(|n| n.is_error));
        assert!(app.game.has_moves());

        app.paste("[White \"A\"]\n\n1. e4 *\n\n[White \"B\"]\n\n1. d4 *".to_owned());
        assert_eq!(app.choice.map(|(_, entries)| entries.len()), Some(2));
    }

    #[test]
    fn suggested_file_name() {
        let mut game = Game::new();
        assert_eq!(file_name(&game), "ajedrez.pgn");
        game.headers = vec![
            ("White".to_owned(), "Pérez, Ana".to_owned()),
            ("Black".to_owned(), "../x".to_owned()),
        ];
        assert_eq!(file_name(&game), "Pérez__Ana-___x.pgn");
    }
}
