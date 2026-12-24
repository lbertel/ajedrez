mod board;
mod game;
mod i18n;

use std::sync::Arc;

use eframe::egui::{
    self, Align, FontData, FontDefinitions, FontFamily, Key, KeyboardShortcut, Modifiers,
    ViewportBuilder, ViewportCommand,
};
use shakmaty::Color;

use board::BoardView;
use game::{Game, Status};
use i18n::I18n;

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

fn main() -> eframe::Result {
    let i18n = I18n::from_system();
    let title = i18n.tr("app-title");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ajedrez")
            .with_inner_size([720.0, 800.0])
            .with_min_inner_size([360.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_fonts(fonts());
            Ok(Box::new(App {
                game: Game::new(),
                board: BoardView::default(),
                i18n,
            }))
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
    i18n: I18n,
}

impl App {
    fn undo(&mut self) {
        self.game.undo();
        self.board.reset();
    }

    fn redo(&mut self) {
        self.game.redo();
        self.board.reset();
    }

    fn shortcuts(&mut self, ui: &egui::Ui) {
        let pressed = |shortcuts: &[KeyboardShortcut]| {
            ui.input_mut(|i| shortcuts.iter().any(|s| i.consume_shortcut(s)))
        };
        if pressed(&REDO) {
            self.redo();
        }
        if pressed(&UNDO) {
            self.undo();
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(self.i18n.tr("action-new-game")).clicked() {
                self.game = Game::new();
                self.board.reset();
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
            let title = self.i18n.tr("app-title");
            ui.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shortcuts(ui);
        egui::Panel::top("toolbar").show(ui, |ui| self.toolbar(ui));
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(self.i18n.tr(status_key(self.game.status())));
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(mv) = self.board.show(ui, &self.game) {
                self.game.play(mv);
                // La barra y el estado ya se han dibujado con la posición anterior.
                ui.request_repaint();
            }
        });
    }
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
