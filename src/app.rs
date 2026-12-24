//! Ventana principal: menús, panel lateral, tablero y acciones.

use std::{
    path::Path,
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Align, Button, CentralPanel, Color32, Context, Event, Frame, Key, KeyboardShortcut,
    Label, Layout, MenuBar, Modifiers, Panel, Rect, RichText, Sense, Ui, UiBuilder, Vec2,
    ViewportCommand, vec2,
};
use fluent_bundle::FluentValue;
use shakmaty::{Chess, Color, EnPassantMode, Position, Role, fen::Fen};

use crate::{
    analysis::{AnalysisResponse, AnalysisView},
    board::{BAR_SPACE, BoardView, Overlay},
    config::Config,
    dialogs::{self, PlayForm, ReviewForm, SettingsForm, Unsaved},
    editor::{After, Editor, EditorResponse},
    endgames::{Goal, HOLD_MOVES, Practice},
    files::{FileEvent, Files, Source},
    game::{Game, NodeId, ROOT, Status},
    i18n::I18n,
    moves::MovesView,
    pgn::{self, Entry, ReadError},
    pieces::Pieces,
    play::{Ending, MAX_LEVEL, Match, Settings, Side, Strength, format_time},
    review::{Limit, Review, ReviewResponse, graph_height},
    system_theme::{self, Palette},
    theme::{self, BoardColors, primary_button, secondary},
};

/// Por debajo de este tiempo el reloj avisa con color.
const LOW_TIME: Duration = Duration::from_secs(20);
/// Alto de la franja con el nombre, las capturas y el reloj de un jugador.
const STRIP_HEIGHT: f32 = 50.0;
/// Lado de las piezas capturadas.
const CAPTURED_SIZE: f32 = 22.0;
/// Separación entre las capturadas iguales, que se solapan.
const CAPTURED_STEP: f32 = 10.0;

const fn plain(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::NONE, key)
}

const fn ctrl(key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(Modifiers::COMMAND, key)
}

/// Órdenes con atajo de teclado; también son las entradas de los menús.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    New,
    Play,
    Practice,
    Open,
    Save,
    Quit,
    Undo,
    Redo,
    Paste,
    CopyFen,
    CopyPgn,
    Edit,
    Settings,
    Previous,
    Next,
    Start,
    End,
    Flip,
    Analysis,
    Review,
    Shortcuts,
}

impl Command {
    const ALL: [Command; 21] = [
        Command::New,
        Command::Play,
        Command::Practice,
        Command::Open,
        Command::Save,
        Command::Quit,
        // Antes que `Undo`: Ctrl+Mayús+Z también coincide con Ctrl+Z.
        Command::Redo,
        Command::Undo,
        Command::Paste,
        Command::CopyFen,
        Command::CopyPgn,
        Command::Edit,
        Command::Settings,
        Command::Previous,
        Command::Next,
        Command::Start,
        Command::End,
        Command::Flip,
        Command::Analysis,
        Command::Review,
        Command::Shortcuts,
    ];

    fn key(self) -> &'static str {
        match self {
            Command::New => "action-new-game",
            Command::Play => "action-play",
            Command::Practice => "action-practice",
            Command::Open => "action-open",
            Command::Save => "action-save-as",
            Command::Quit => "action-quit",
            Command::Undo => "action-undo",
            Command::Redo => "action-redo",
            Command::Paste => "action-paste",
            Command::CopyFen => "action-copy-fen",
            Command::CopyPgn => "action-copy-pgn",
            Command::Edit => "action-edit",
            Command::Settings => "action-settings",
            Command::Previous => "action-previous",
            Command::Next => "action-next",
            Command::Start => "action-start-position",
            Command::End => "action-end-position",
            Command::Flip => "action-flip",
            Command::Analysis => "action-analysis",
            Command::Review => "action-review",
            Command::Shortcuts => "action-shortcuts",
        }
    }

    fn shortcut(self) -> Option<KeyboardShortcut> {
        Some(match self {
            Command::New => ctrl(Key::N),
            Command::Play => ctrl(Key::J),
            Command::Practice => plain(Key::P),
            Command::Open => ctrl(Key::O),
            Command::Save => ctrl(Key::S),
            Command::Quit => ctrl(Key::Q),
            Command::Undo => ctrl(Key::Z),
            Command::Redo => {
                KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::Z)
            }
            // Llega como `Event::Paste`, no como tecla.
            Command::Paste => ctrl(Key::V),
            Command::CopyFen | Command::CopyPgn => return None,
            Command::Edit => plain(Key::E),
            Command::Settings => ctrl(Key::Comma),
            Command::Previous => plain(Key::ArrowLeft),
            Command::Next => plain(Key::ArrowRight),
            Command::Start => plain(Key::Home),
            Command::End => plain(Key::End),
            Command::Flip => plain(Key::F),
            Command::Analysis => plain(Key::A),
            Command::Review => plain(Key::R),
            Command::Shortcuts => plain(Key::F1),
        })
    }
}

/// Acción que sustituye la partida actual, así que antes avisa si no está guardada.
enum Action {
    New,
    Open,
    Paste(String),
    Play {
        settings: Settings,
        from_current: bool,
    },
    /// Practicar el final con este índice.
    Practice(usize),
    /// Usar la posición del editor.
    Use {
        position: Chess,
        after: After,
    },
    Quit,
}

/// Cómo seguir después de practicar un final.
enum PracticeChoice {
    Start(usize),
    Run(Command),
}

enum Dialog {
    Play(PlayForm),
    Endgames,
    Review(ReviewForm),
    Settings(SettingsForm),
    Shortcuts,
    Unsaved(Action),
    Resign,
    Games(Source, Vec<Entry>),
}

/// Aviso de la barra de estado; se quita al hacer otra cosa.
struct Notice {
    text: String,
    is_error: bool,
}

pub struct App {
    game: Game,
    /// Revisión de `game` que está guardada o recién cargada.
    saved_revision: u64,
    /// Partida contra el motor, en curso o recién terminada.
    versus: Option<Match>,
    /// Final que se practica en `versus`.
    practice: Option<Practice>,
    /// Presente mientras se edita la posición; la partida no cambia hasta terminar.
    editor: Option<Editor>,
    board: BoardView,
    /// Figuras pequeñas para las piezas capturadas.
    captured: Pieces,
    analysis: AnalysisView,
    /// Revisión de la partida, en curso o terminada.
    review: Option<Review>,
    moves: MovesView,
    files: Files,
    /// Revisión que se está guardando y qué hacer después.
    saving: Option<(u64, Option<Action>)>,
    dialog: Option<Dialog>,
    notice: Option<Notice>,
    /// Se ha confirmado la salida.
    quitting: bool,
    config: Config,
    /// Colores del escritorio y avisos de sus cambios.
    palette: Option<Palette>,
    palette_changes: Option<Receiver<Palette>>,
    i18n: I18n,
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

impl App {
    pub fn new(config: Config, i18n: I18n) -> Self {
        let game = Game::new();
        Self {
            saved_revision: game.revision(),
            game,
            versus: None,
            practice: None,
            editor: None,
            board: BoardView::default(),
            captured: Pieces::default(),
            analysis: AnalysisView::default(),
            review: None,
            moves: MovesView::default(),
            files: Files::default(),
            saving: None,
            dialog: None,
            notice: None,
            quitting: false,
            config,
            palette: None,
            palette_changes: None,
            i18n,
        }
    }

    /// Toma los colores del tema del escritorio y sigue sus cambios.
    pub fn follow_system_theme(&mut self, ctx: &Context) {
        self.palette = Palette::load();
        self.palette_changes = Some(system_theme::watch(ctx, self.palette));
        self.apply_theme(ctx);
    }

    fn apply_theme(&self, ctx: &Context) {
        theme::apply_colors(ctx, self.config.theme, self.palette.as_ref());
    }

    /// Lo que no depende de dibujar: también se ejecuta con la ventana oculta.
    fn tick(&mut self, ctx: &Context) {
        self.poll_files(ctx);
        let changes = self.palette_changes.as_ref();
        if let Some(palette) = changes.and_then(|changes| changes.try_iter().last()) {
            self.palette = Some(palette);
            self.apply_theme(ctx);
        }
        if let Some(review) = &mut self.review
            && review.update(&self.game)
        {
            ctx.request_repaint();
        }
        if let Some(versus) = &mut self.versus {
            let now = Instant::now();
            if versus.update(&mut self.game, now) {
                self.board.reset();
                self.notice = None;
                ctx.request_repaint();
            }
            if let Some(practice) = &self.practice
                && practice.endgame().goal == Goal::Draw
                && versus.draw_if_held(&mut self.game, HOLD_MOVES, now)
            {
                ctx.request_repaint();
            }
            if let Some(tick) = versus.next_tick(now) {
                ctx.request_repaint_after(tick);
            }
        }
        if self.record_practice() {
            self.config.save();
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.check_close(ui.ctx());
        self.shortcuts(ui);
        Panel::top("menu").show(ui, |ui| self.menu(ui));
        Panel::bottom("status").show(ui, |ui| self.status_bar(ui));

        if self.versus.is_none() && self.editor.is_none() {
            self.analysis.update(&self.game, self.config.lines);
        }
        Panel::right("side")
            .default_size(360.0)
            .size_range(280.0..=520.0)
            .show(ui, |ui| self.side_panel(ui));
        CentralPanel::default().show(ui, |ui| self.board_area(ui));
        self.show_dialog(ui.ctx());
    }

    // Acciones

    fn is_playing(&self) -> bool {
        self.versus.as_ref().is_some_and(|v| v.ending().is_none())
    }

    fn is_reviewing(&self) -> bool {
        self.review.as_ref().is_some_and(Review::is_running)
    }

    fn is_modified(&self) -> bool {
        // Un ejercicio se repite muchas veces: no se pregunta si guardarlo.
        self.practice.is_none()
            && self.game.has_moves()
            && self.game.revision() != self.saved_revision
    }

    fn is_enabled(&self, command: Command) -> bool {
        if self.editor.is_some() {
            return matches!(
                command,
                Command::Quit
                    | Command::Paste
                    | Command::CopyFen
                    | Command::Settings
                    | Command::Flip
                    | Command::Shortcuts
            );
        }
        match command {
            Command::Edit => !self.is_playing() && !self.is_reviewing() && !self.files.is_busy(),
            Command::Review => self.game.has_moves() && !self.is_playing() && !self.is_reviewing(),
            Command::Open | Command::Save => !self.files.is_busy(),
            Command::Undo => match &self.versus {
                Some(versus) => versus.can_take_back(&self.game),
                None => self.game.can_undo(),
            },
            Command::Redo => self.versus.is_none() && self.game.can_redo(),
            Command::Previous | Command::Start => self.game.can_undo(),
            Command::Next | Command::End => self.game.can_redo(),
            Command::Analysis => !self.is_playing() && !self.is_reviewing(),
            _ => true,
        }
    }

    fn run(&mut self, command: Command, ctx: &Context) {
        if !self.is_enabled(command) {
            return;
        }
        match command {
            Command::New => self.request(Action::New, ctx),
            Command::Play => self.open_play(false),
            Command::Practice => self.dialog = Some(Dialog::Endgames),
            Command::Open => self.request(Action::Open, ctx),
            Command::Save => self.save(None, ctx),
            Command::Quit => self.request(Action::Quit, ctx),
            Command::Undo => {
                if let Some(versus) = &mut self.versus {
                    versus.take_back(&mut self.game);
                } else {
                    self.game.undo();
                }
                self.board.reset();
            }
            Command::Redo | Command::Next => {
                self.game.redo();
                self.board.reset();
            }
            Command::Previous => {
                self.game.undo();
                self.board.reset();
            }
            Command::Start => self.go_to(ROOT),
            Command::End => {
                self.game.go_to_end();
                self.board.reset();
            }
            // La respuesta llega como `Event::Paste`.
            Command::Paste => ctx.send_viewport_cmd(ViewportCommand::RequestPaste),
            Command::CopyFen => {
                let fen = match &self.editor {
                    None => Ok(self.game.fen()),
                    Some(editor) => editor.position().map(|position| {
                        Fen::from_position(&position, EnPassantMode::Legal).to_string()
                    }),
                };
                match fen {
                    Ok(fen) => {
                        ctx.copy_text(fen);
                        self.info("notice-copied-fen", &[]);
                    }
                    Err(problems) => self.error(problems[0], &[]),
                }
            }
            Command::CopyPgn => {
                ctx.copy_text(pgn::write_game(&self.game));
                self.info("notice-copied-pgn", &[]);
            }
            Command::Edit => {
                let setup = self.game.position().to_setup(EnPassantMode::PseudoLegal);
                let mut editor = Editor::new(&setup);
                editor.resume_analysis = self.analysis.is_active();
                self.analysis.stop();
                self.board.reset();
                self.notice = None;
                self.editor = Some(editor);
            }
            Command::Settings => self.open_settings(),
            Command::Flip => self.board.flip(),
            Command::Analysis => self.toggle_analysis(ctx),
            Command::Review => {
                let positions = self.game.main_line().len();
                let form = ReviewForm::new(self.config.review, positions);
                self.dialog = Some(Dialog::Review(form));
            }
            Command::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
        }
    }

    /// Ejecuta la acción, o pregunta antes si se perderían cambios.
    fn request(&mut self, action: Action, ctx: &Context) {
        if self.is_modified() {
            self.dialog = Some(Dialog::Unsaved(action));
        } else {
            self.perform(action, ctx);
        }
    }

    fn perform(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::New => self.set_game(Game::new()),
            Action::Open => self.files.open(self.i18n.tr("action-open"), ctx),
            Action::Paste(text) => self.paste(text),
            Action::Play {
                settings,
                from_current,
            } => self.start_match(settings, from_current, ctx),
            Action::Practice(index) => self.start_practice(index, ctx),
            Action::Use { position, after } => {
                let resume = self.close_editor();
                self.set_game(Game::from_position(position));
                self.after_edit(after, resume, ctx);
            }
            Action::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn open_play(&mut self, from_current: bool) {
        let can_use_current =
            *self.game.position() != *Game::new().position() && !self.game.status().is_over();
        let mut form = PlayForm::new(self.config.play, can_use_current);
        form.from_current = from_current && can_use_current;
        self.dialog = Some(Dialog::Play(form));
    }

    fn finish_edit(&mut self, after: After, ctx: &Context) {
        let Some(Ok(position)) = self.editor.as_ref().map(Editor::position) else {
            return;
        };
        if position == *self.game.position() {
            // Sin cambios se conserva la partida, con sus jugadas.
            let resume = self.close_editor();
            self.leave_match();
            self.after_edit(after, resume, ctx);
        } else {
            // El editor sigue abierto hasta que se acepte perder la partida.
            self.request(Action::Use { position, after }, ctx);
        }
    }

    fn cancel_edit(&mut self, ctx: &Context) {
        if self.close_editor() {
            self.analysis.start(&self.config, ctx);
        }
    }

    /// Devuelve si el análisis estaba activo antes de editar.
    fn close_editor(&mut self) -> bool {
        self.notice = None;
        self.editor.take().is_some_and(|e| e.resume_analysis)
    }

    fn after_edit(&mut self, after: After, resume_analysis: bool, ctx: &Context) {
        match after {
            After::Nothing if !resume_analysis => {}
            After::Nothing | After::Analyze => self.analysis.start(&self.config, ctx),
            After::Play => self.open_play(true),
        }
    }

    fn check_close(&mut self, ctx: &Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.is_modified() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::Unsaved(Action::Quit));
        }
    }

    fn set_game(&mut self, game: Game) {
        self.saved_revision = game.revision();
        self.game = game;
        self.versus = None;
        self.practice = None;
        self.editor = None;
        self.review = None;
        self.board.reset();
        self.moves = MovesView::default();
        self.notice = None;
    }

    fn start_match(&mut self, settings: Settings, from_current: bool, ctx: &Context) {
        let game = if from_current {
            Game::from_position(self.game.position().clone())
        } else {
            Game::new()
        };
        self.launch_match(game, settings, ctx);
        if self.config.play != settings {
            self.config.play = settings;
            self.config.save();
        }
    }

    fn start_practice(&mut self, index: usize, ctx: &Context) {
        let practice = Practice::new(index);
        let endgame = practice.endgame();
        let settings = Settings {
            side: endgame.human().fold_wb(Side::White, Side::Black),
            strength: Strength::Level(MAX_LEVEL),
            time: None,
        };
        let mut game = Game::from_position(endgame.position());
        game.set_header("Event", &self.i18n.tr(&endgame.name_key()));
        self.launch_match(game, settings, ctx);
        self.practice = Some(practice);
    }

    /// Apunta el final como resuelto si se acaba de lograr. Devuelve si hay que guardarlo.
    fn record_practice(&mut self) -> bool {
        let (Some(practice), Some(versus)) = (&mut self.practice, &self.versus) else {
            return false;
        };
        let Some(ending) = versus.ending().filter(|_| !practice.recorded) else {
            return false;
        };
        practice.recorded = true;
        let endgame = practice.endgame();
        let solved = &mut self.config.solved;
        let is_new = endgame.goal.is_met(ending, versus.human())
            && !solved.iter().any(|id| id == endgame.id);
        if is_new {
            solved.push(endgame.id.to_owned());
        }
        is_new
    }

    /// La partida pasa a ser un árbol normal, para analizarla o cambiarla.
    fn leave_match(&mut self) {
        self.versus = None;
        if self.practice.take().is_some() {
            // Lo que se añada desde aquí sí se avisa.
            self.saved_revision = self.game.revision();
        }
    }

    fn launch_match(&mut self, game: Game, settings: Settings, ctx: &Context) {
        self.set_game(game);
        self.analysis.stop();
        let versus = Match::start(
            &mut self.game,
            settings,
            Path::new(&self.config.engine),
            &self.i18n.tr("player-human"),
            ctx,
        );
        self.board.show_from(versus.human());
        self.versus = Some(versus);
    }

    fn start_review(&mut self, limit: Limit, ctx: &Context) {
        self.leave_match();
        // Un solo motor a la vez.
        self.analysis.stop();
        let engine = Path::new(&self.config.engine);
        self.review = Some(Review::start(&self.game, limit, engine, ctx));
        if self.config.review != limit {
            self.config.review = limit;
            self.config.save();
        }
    }

    fn toggle_analysis(&mut self, ctx: &Context) {
        // Al analizar, la partida terminada pasa a ser un árbol normal.
        self.leave_match();
        self.analysis.toggle(&self.config, ctx);
    }

    fn go_to(&mut self, node: NodeId) {
        self.game.go_to(node);
        self.board.reset();
    }

    fn info(&mut self, key: &str, args: &[(&str, FluentValue)]) {
        self.notice = Some(Notice {
            text: self.i18n.tr_with(key, args),
            is_error: false,
        });
    }

    fn error(&mut self, key: &str, args: &[(&str, FluentValue)]) {
        self.info(key, args);
        if let Some(notice) = &mut self.notice {
            notice.is_error = true;
        }
    }

    // Archivos y portapapeles

    fn save(&mut self, then: Option<Action>, ctx: &Context) {
        if self.files.is_busy() {
            return;
        }
        self.saving = Some((self.game.revision(), then));
        let title = self.i18n.tr("action-save");
        let text = pgn::write_game(&self.game);
        self.files.save(title, file_name(&self.game), text, ctx);
    }

    fn poll_files(&mut self, ctx: &Context) {
        let Some(event) = self.files.poll() else {
            return;
        };
        let saving = self.saving.take();
        let io_error = |err: std::io::Error| [("error", FluentValue::from(err.to_string()))];
        match event {
            FileEvent::Opened(source, entries) => {
                self.choose_game(source, entries, "error-no-games");
            }
            FileEvent::Saved(path) => {
                self.info(
                    "notice-saved",
                    &[("path", path.display().to_string().into())],
                );
                if let Some((revision, then)) = saving {
                    self.saved_revision = revision;
                    if let Some(action) = then {
                        // Puede haber cambios hechos mientras se guardaba.
                        self.request(action, ctx);
                    }
                }
            }
            FileEvent::ReadFailed(err) => self.error("error-read", &io_error(err)),
            FileEvent::WriteFailed(err) => self.error("error-write", &io_error(err)),
            FileEvent::ManyGames => self.error("error-many-games", &[]),
            FileEvent::Cancelled => {}
        }
    }

    /// Carga la partida si solo hay una; si hay más, muestra la lista.
    fn choose_game(&mut self, source: Source, entries: Vec<Entry>, empty_key: &str) {
        match entries.as_slice() {
            [] => self.error(empty_key, &[]),
            [entry] => self.load_game(&source, entry.index),
            _ => self.dialog = Some(Dialog::Games(source, entries)),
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

    // Interfaz

    fn shortcuts(&mut self, ui: &Ui) {
        // Al editar un texto las teclas son suyas, y los diálogos bloquean lo demás.
        if self.dialog.is_some() || ui.text_edit_focused() {
            return;
        }
        for command in Command::ALL {
            let pressed = command
                .shortcut()
                .is_some_and(|shortcut| ui.input_mut(|i| i.consume_shortcut(&shortcut)));
            if pressed && command != Command::Paste {
                self.run(command, ui.ctx());
            }
        }
        let pasted = ui.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        if let Some(text) = pasted {
            if let Some(editor) = &mut self.editor {
                // En el editor vale cualquier FEN, aunque la posición no sea válida.
                match text.trim().parse::<Fen>() {
                    Ok(fen) => {
                        editor.load(fen.as_setup());
                        self.notice = None;
                    }
                    Err(_) => self.error("error-paste-fen", &[]),
                }
                return;
            }
            self.request(Action::Paste(text), ui.ctx());
        }
    }

    fn menu(&mut self, ui: &mut Ui) {
        const MENUS: [(&str, &[&[Command]]); 4] = [
            (
                "menu-game",
                &[
                    &[Command::New, Command::Play, Command::Practice],
                    &[Command::Open, Command::Save],
                    &[Command::Quit],
                ],
            ),
            (
                "menu-edit",
                &[
                    &[Command::Undo, Command::Redo],
                    &[Command::CopyFen, Command::CopyPgn, Command::Paste],
                    &[Command::Edit],
                    &[Command::Settings],
                ],
            ),
            (
                "menu-view",
                &[
                    &[
                        Command::Previous,
                        Command::Next,
                        Command::Start,
                        Command::End,
                    ],
                    &[Command::Flip],
                    &[Command::Analysis, Command::Review],
                ],
            ),
            ("menu-help", &[&[Command::Shortcuts]]),
        ];
        MenuBar::new().ui(ui, |ui| {
            for (title, groups) in MENUS {
                ui.menu_button(self.i18n.tr(title), |ui| {
                    ui.set_min_width(260.0);
                    for (index, group) in groups.iter().enumerate() {
                        if index > 0 {
                            ui.separator();
                        }
                        for &command in *group {
                            self.menu_item(ui, command);
                        }
                    }
                });
            }
        });
    }

    fn menu_item(&mut self, ui: &mut Ui, command: Command) {
        let mut button = Button::new(self.i18n.tr(command.key()));
        if let Some(shortcut) = command.shortcut() {
            button = button.shortcut_text(ui.format_shortcut(&shortcut));
        }
        if command == Command::Analysis {
            button = button.selected(self.analysis.is_active());
        }
        if ui.add_enabled(self.is_enabled(command), button).clicked() {
            self.run(command, ui.ctx());
            ui.close();
        }
    }

    fn status_bar(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let status = match &self.versus {
                _ if self.editor.is_some() => self.i18n.tr("edit-title"),
                Some(versus) if versus.ending().is_none() => {
                    if versus.is_human_turn(&self.game) {
                        self.i18n.tr("status-your-turn")
                    } else {
                        let name = versus.engine_name().to_owned();
                        self.i18n
                            .tr_with("status-thinking", &[("engine", name.into())])
                    }
                }
                // La partida puede terminar sin que se note en el tablero, como al abandonar.
                Some(versus) if versus.can_show_ending(&self.game) => versus
                    .ending()
                    .map_or_else(String::new, |ending| ending_texts(ending, &self.i18n).0),
                _ => self.i18n.tr(status_key(self.game.status())),
            };
            ui.label(status);
            if let Some(notice) = &self.notice {
                ui.separator();
                let mut text = RichText::new(&notice.text);
                if notice.is_error {
                    text = text.color(ui.visuals().error_fg_color);
                }
                ui.label(text);
            }
        });
    }

    fn side_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        if let Some(editor) = &mut self.editor {
            match editor.show_panel(ui, &self.i18n) {
                EditorResponse::None => return,
                EditorResponse::Flip => self.board.flip(),
                EditorResponse::CopyFen => self.run(Command::CopyFen, ui.ctx()),
                EditorResponse::Cancel => self.cancel_edit(ui.ctx()),
                EditorResponse::Finish(after) => self.finish_edit(after, ui.ctx()),
            }
            ui.request_repaint();
            return;
        }
        // La navegación va abajo, siempre en el mismo sitio.
        Panel::bottom("navigation").show(ui, |ui| self.navigation(ui));
        if self.versus.is_some() {
            self.match_panel(ui);
        } else {
            self.free_panel(ui);
        }
        ui.separator();
        if self.game.has_moves() {
            let review = self.review.as_ref();
            if let Some(node) = self.moves.show(ui, &self.game, review) {
                self.go_to(node);
                ui.request_repaint();
            }
        } else {
            ui.add_space(8.0);
            let key = if self.versus.is_some() {
                "moves-empty"
            } else {
                "moves-empty-hint"
            };
            ui.label(secondary(ui, self.i18n.tr(key)));
        }
    }

    fn navigation(&mut self, ui: &mut Ui) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            for (command, icon) in [
                (Command::Start, "«"),
                (Command::Previous, "‹"),
                (Command::Next, "›"),
                (Command::End, "»"),
            ] {
                let button =
                    Button::new(RichText::new(icon).size(18.0)).min_size([44.0, 28.0].into());
                self.icon_button(ui, command, button);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let button =
                    Button::new(RichText::new("⇅").size(16.0)).min_size([44.0, 28.0].into());
                self.icon_button(ui, Command::Flip, button);
            });
        });
    }

    /// Botón con icono: su nombre y su atajo salen al pasar el ratón.
    fn icon_button(&mut self, ui: &mut Ui, command: Command, button: Button) {
        let mut hint = self.i18n.tr(command.key());
        if let Some(shortcut) = command.shortcut() {
            hint = format!("{hint} ({})", ui.format_shortcut(&shortcut));
        }
        let response = ui
            .add_enabled(self.is_enabled(command), button)
            .on_hover_text(&hint)
            .on_disabled_hover_text(&hint);
        if response.clicked() {
            self.run(command, ui.ctx());
            ui.request_repaint();
        }
    }

    fn free_panel(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            // Solo un botón destacado: el análisis y la revisión ya tienen el suyo.
            let text = self.i18n.tr(Command::Play.key());
            let play = if self.analysis.is_active() || self.review.is_some() {
                Button::new(text)
            } else {
                primary_button(ui, text)
            };
            if ui.add(play).clicked() {
                self.run(Command::Play, ui.ctx());
            }
            let analysis = Button::new(self.i18n.tr(Command::Analysis.key()))
                .selected(self.analysis.is_active());
            self.icon_button(ui, Command::Analysis, analysis);
            let review = Button::new(self.i18n.tr(Command::Review.key()));
            self.icon_button(ui, Command::Review, review);
            let practice = Button::new(self.i18n.tr(Command::Practice.key()));
            self.icon_button(ui, Command::Practice, practice);
        });
        self.review_panel(ui);
        if !self.analysis.is_active() {
            return;
        }
        ui.separator();
        match self.analysis.show(ui, &self.i18n, &mut self.config) {
            AnalysisResponse::None => {}
            AnalysisResponse::ConfigChanged => {
                self.config.save();
                ui.request_repaint();
            }
            AnalysisResponse::OpenSettings => self.open_settings(),
        }
    }

    fn review_panel(&mut self, ui: &mut Ui) {
        let Some(review) = &mut self.review else {
            return;
        };
        ui.separator();
        match review.show_panel(ui, &self.game, &self.i18n) {
            ReviewResponse::None => return,
            ReviewResponse::Close => self.review = None,
            ReviewResponse::Annotate => {
                review.annotate(&mut self.game);
                self.info("notice-annotated", &[]);
            }
            ReviewResponse::OpenSettings => self.open_settings(),
        }
        ui.request_repaint();
    }

    fn match_panel(&mut self, ui: &mut Ui) {
        if let (Some(practice), Some(versus)) = (&self.practice, &self.versus)
            && let Some(ending) = versus.ending()
            && !matches!(ending, Ending::EngineFailed(_))
        {
            let action = self.practice_result(ui, practice, ending, versus.human());
            match action {
                Some(PracticeChoice::Start(index)) => {
                    self.request(Action::Practice(index), ui.ctx());
                }
                Some(PracticeChoice::Run(command)) => self.run(command, ui.ctx()),
                None => {}
            }
            return;
        }
        let Some(versus) = &mut self.versus else {
            return;
        };
        let i18n = &self.i18n;
        if let Some(ending) = versus.ending() {
            let (title, reason) = ending_texts(ending, i18n);
            let failed = matches!(ending, Ending::EngineFailed(_));
            let settings = versus.settings();
            Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading(title);
                ui.label(reason);
            });
            ui.add_space(4.0);
            let mut clicked = None;
            ui.horizontal_wrapped(|ui| {
                let main = if failed {
                    Command::Settings
                } else {
                    Command::Analysis
                };
                let key = if failed {
                    "action-settings"
                } else {
                    "action-analyze-game"
                };
                if ui.add(primary_button(ui, i18n.tr(key))).clicked() {
                    clicked = Some(main);
                }
                let review = Button::new(i18n.tr(Command::Review.key()));
                if ui.add_enabled(self.game.has_moves(), review).clicked() {
                    clicked = Some(Command::Review);
                }
                if ui.button(i18n.tr("action-rematch")).clicked() {
                    clicked = Some(Command::Play);
                }
            });
            match clicked {
                // Otra partida con las mismas opciones, sin pasar por el diálogo.
                Some(Command::Play) => {
                    let action = Action::Play {
                        settings,
                        from_current: false,
                    };
                    self.request(action, ui.ctx());
                }
                Some(command) => self.run(command, ui.ctx()),
                None => {}
            }
            return;
        }

        if let Some(practice) = &mut self.practice {
            let endgame = practice.endgame();
            Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.heading(i18n.tr(&endgame.name_key()));
                let moves = [("moves", HOLD_MOVES.into())];
                let key = match endgame.goal {
                    Goal::Win => "practice-win",
                    Goal::Draw => "practice-draw",
                };
                ui.label(i18n.tr_with(key, &moves));
                if practice.hint {
                    ui.label(secondary(ui, i18n.tr(&endgame.hint_key())));
                } else if ui.button(i18n.tr("action-hint")).clicked() {
                    practice.hint = true;
                }
            });
            ui.add_space(4.0);
        }
        let practicing = self.practice.as_ref().map(|practice| practice.index);

        let mut resign = false;
        let mut offer = false;
        let mut repeat = false;
        let mut take_back = false;
        ui.horizontal_wrapped(|ui| {
            let enabled = versus.can_take_back(&self.game);
            take_back = ui
                .add_enabled(enabled, Button::new(i18n.tr("action-take-back")))
                .on_disabled_hover_text(i18n.tr("take-back-disabled"))
                .clicked();
            if practicing.is_some() {
                repeat = ui.button(i18n.tr("action-repeat")).clicked();
                return;
            }
            let enabled = versus.can_offer_draw(&self.game);
            offer = ui
                .add_enabled(enabled, Button::new(i18n.tr("action-offer-draw")))
                .on_disabled_hover_text(i18n.tr("offer-draw-disabled"))
                .clicked();
            resign = ui.button(i18n.tr("action-resign")).clicked();
        });
        if let Some(index) = practicing.filter(|_| repeat) {
            self.request(Action::Practice(index), ui.ctx());
        } else if take_back {
            self.run(Command::Undo, ui.ctx());
        } else if resign {
            self.dialog = Some(Dialog::Resign);
        } else if offer && !versus.offer_draw(&mut self.game, Instant::now()) {
            let name = versus.engine_name().to_owned();
            self.info("notice-draw-declined", &[("engine", name.into())]);
        }
    }

    /// Si se ha logrado el objetivo del final, por qué, y cómo seguir.
    fn practice_result(
        &self,
        ui: &mut Ui,
        practice: &Practice,
        ending: &Ending,
        human: Color,
    ) -> Option<PracticeChoice> {
        let i18n = &self.i18n;
        let endgame = practice.endgame();
        let success = endgame.goal.is_met(ending, human);
        Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(secondary(ui, i18n.tr(&endgame.name_key())));
            ui.heading(i18n.tr(if success {
                "practice-solved"
            } else {
                "practice-failed"
            }));
            let (result, reason) = ending_texts(ending, i18n);
            ui.label(format!("{result}. {reason}"));
            if !success {
                ui.label(secondary(ui, i18n.tr(&endgame.hint_key())));
            }
        });
        ui.add_space(4.0);
        let mut choice = None;
        ui.horizontal_wrapped(|ui| {
            let next = practice.next(&self.config.solved).filter(|_| success);
            if let Some(next) = next
                && ui
                    .add(primary_button(ui, i18n.tr("action-next-endgame")))
                    .clicked()
            {
                choice = Some(PracticeChoice::Start(next));
            }
            let repeat = i18n.tr("action-repeat");
            let repeat = if success {
                Button::new(repeat)
            } else {
                primary_button(ui, repeat)
            };
            if ui.add(repeat).clicked() {
                choice = Some(PracticeChoice::Start(practice.index));
            }
            for (command, enabled) in [
                (Command::Review, self.game.has_moves()),
                (Command::Practice, true),
            ] {
                let button = Button::new(i18n.tr(command.key()));
                if ui.add_enabled(enabled, button).clicked() {
                    choice = Some(PracticeChoice::Run(command));
                }
            }
        });
        choice
    }

    fn board_area(&mut self, ui: &mut Ui) {
        if let Some(editor) = &mut self.editor {
            editor.show_board(ui, self.board.bottom().is_black());
            return;
        }
        let overlay = match &self.versus {
            Some(versus) => Overlay {
                locked: !versus.can_move(&self.game),
                ..Overlay::default()
            },
            None if self.analysis.is_active() => self.analysis.overlay(&self.game),
            None => {
                let review = self.review.as_ref();
                let hint = review.and_then(|review| review.hint(self.game.current()));
                Overlay {
                    locked: false,
                    // La barra no desaparece en las variantes: el tablero cambiaría de tamaño.
                    white_share: review.map(|_| hint.map_or(0.5, |(share, _)| share)),
                    arrow: hint.and_then(|(_, arrow)| arrow),
                }
            }
        };
        // Los jugadores y la gráfica van pegados al tablero, y el conjunto centrado.
        let area = ui.available_rect_before_wrap();
        let bar = overlay.white_share.map_or(0.0, |_| BAR_SPACE);
        let graph = self
            .review
            .as_ref()
            .map_or(0.0, |_| graph_height(area) + 8.0);
        let extra = 2.0 * STRIP_HEIGHT + graph;
        let side = (area.width() - bar).min(area.height() - extra);
        let area = Rect::from_center_size(area.center(), vec2(side + bar, side + extra));
        let (top_strip, rest) = area.split_top_bottom_at_y(area.top() + STRIP_HEIGHT);
        let (area, rest) = rest.split_top_bottom_at_y(rest.top() + side);
        let (bottom_strip, graph) = rest.split_top_bottom_at_y(rest.top() + STRIP_HEIGHT);
        self.captured.prepare(ui.ctx(), CAPTURED_SIZE);
        let bottom = self.board.bottom();
        for (rect, color) in [(top_strip, !bottom), (bottom_strip, bottom)] {
            let rect = rect.with_min_x(rect.left() + bar);
            ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
                self.player_strip(ui, color);
            });
        }
        if let Some(review) = &self.review {
            let graph = graph.with_min_y(graph.top() + 8.0);
            let target = ui
                .scope_builder(UiBuilder::new().max_rect(graph), |ui| {
                    review.show_graph(ui, &self.game)
                })
                .inner;
            if let Some(node) = target {
                self.go_to(node);
                ui.request_repaint();
            }
        }
        let chosen = ui
            .scope_builder(UiBuilder::new().max_rect(area), |ui| {
                self.board.show(ui, &self.game, &overlay)
            })
            .inner;
        if let Some(mv) = chosen {
            match &mut self.versus {
                Some(versus) => versus.human_move(&mut self.game, mv, Instant::now()),
                None => self.game.play(mv),
            };
            self.notice = None;
            // Lo demás ya se ha dibujado con la posición anterior.
            ui.request_repaint();
        }
    }

    fn player_name(&self, color: Color) -> String {
        if let Some(versus) = &self.versus {
            return if color == versus.human() {
                self.i18n.tr("player-human")
            } else {
                versus.engine_name().to_owned()
            };
        }
        self.game
            .header(color.fold_wb("White", "Black"))
            .filter(|name| !matches!(*name, "" | "?"))
            .map_or_else(
                || self.i18n.tr(color.fold_wb("side-white", "side-black")),
                str::to_owned,
            )
    }

    /// Franja de un jugador: el nombre, debajo lo que ha capturado, y el reloj a la derecha.
    fn player_strip(&self, ui: &mut Ui, color: Color) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(clock) = self.versus.as_ref().and_then(Match::clock) {
                let left = clock.left(color, Instant::now());
                let running = clock.is_running(color);
                let visuals = ui.visuals();
                let (fill, text) = match (running, left < LOW_TIME) {
                    (true, true) => (Color32::from_rgb(0xb0, 0x2a, 0x2a), Color32::WHITE),
                    (true, false) => (visuals.selection.bg_fill, visuals.selection.stroke.color),
                    _ => (visuals.faint_bg_color, visuals.text_color()),
                };
                Frame::new()
                    .fill(fill)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(10, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new(format_time(left)).size(20.0).color(text));
                    });
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(2.0);
                let name = RichText::new(self.player_name(color)).strong().size(15.0);
                ui.add(Label::new(name).truncate());
                self.captured_row(ui, color);
            });
        });
    }

    /// Piezas que ha capturado `color`, agrupadas por tipo, y la suma de su valor.
    fn captured_row(&self, ui: &mut Ui, color: Color) {
        let roles = self.game.captured_by(color);
        if roles.is_empty() {
            return;
        }
        let value: u32 = roles.iter().map(|&role| piece_value(role)).sum();
        // Posición de cada pieza: las iguales se solapan.
        let mut x = 0.0;
        let mut offsets = Vec::with_capacity(roles.len());
        for (i, role) in roles.iter().enumerate() {
            if i > 0 {
                let same = roles[i - 1] == *role;
                x += if same { CAPTURED_STEP } else { CAPTURED_SIZE };
            }
            offsets.push(x);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = CAPTURED_SIZE;
            let size = vec2(x + CAPTURED_SIZE + 4.0, CAPTURED_SIZE);
            let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
            // Fondo de casilla: las figuras negras no se verían sobre un tema oscuro.
            let painter = ui.painter();
            painter.rect_filled(rect, 4.0, BoardColors::get(ui.ctx()).dark);
            for (&role, x) in roles.iter().zip(offsets) {
                let min = rect.min + vec2(x + 2.0, 0.0);
                let rect = Rect::from_min_size(min, Vec2::splat(CAPTURED_SIZE));
                self.captured.paint(painter, rect, role.of(!color));
            }
            let hint = self
                .i18n
                .tr_with("captured-hint", &[("value", value.into())]);
            response.on_hover_text(hint.as_str());
            ui.label(RichText::new(value.to_string()).strong())
                .on_hover_text(hint);
        });
    }

    // Diálogos

    fn open_settings(&mut self) {
        self.dialog = Some(Dialog::Settings(SettingsForm {
            language: self.i18n.current(),
            theme: self.config.theme,
            engine: self.config.engine.clone(),
        }));
    }

    fn apply_settings(&mut self, form: &SettingsForm, ctx: &Context) {
        if form.language != self.i18n.current() {
            self.i18n.select(form.language);
            self.config.language = Some(self.i18n.current_code());
            ctx.send_viewport_cmd(ViewportCommand::Title(self.i18n.tr("app-title")));
        }
        self.config.theme = form.theme;
        self.apply_theme(ctx);
        let engine = form.engine.trim();
        if engine != self.config.engine {
            engine.clone_into(&mut self.config.engine);
            if self.analysis.is_active() {
                self.analysis.start(&self.config, ctx);
            }
        }
        self.config.save();
    }

    fn show_dialog(&mut self, ctx: &Context) {
        // Se saca mientras se dibuja y se devuelve si sigue abierto.
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let i18n = &self.i18n;
        let open = match &mut dialog {
            Dialog::Play(form) => match form.show(ctx, i18n) {
                None => true,
                Some(answer) => {
                    if answer.is_ok() {
                        let action = Action::Play {
                            settings: form.settings(),
                            from_current: form.from_current,
                        };
                        self.request(action, ctx);
                    }
                    false
                }
            },
            Dialog::Endgames => match dialogs::endgames(ctx, i18n, &self.config.solved) {
                None => true,
                Some(answer) => {
                    if let Ok(index) = answer {
                        self.request(Action::Practice(index), ctx);
                    }
                    false
                }
            },
            Dialog::Review(form) => match form.show(ctx, i18n) {
                None => true,
                Some(answer) => {
                    if answer.is_ok() {
                        self.start_review(form.limit(), ctx);
                    }
                    false
                }
            },
            Dialog::Settings(form) => match form.show(ctx, i18n) {
                None => true,
                Some(answer) => {
                    if answer.is_ok() {
                        self.apply_settings(form, ctx);
                    }
                    false
                }
            },
            Dialog::Shortcuts => {
                let rows: Vec<_> = Command::ALL
                    .into_iter()
                    .filter_map(|c| Some((c.key(), ctx.format_shortcut(&c.shortcut()?))))
                    .collect();
                dialogs::shortcuts(ctx, i18n, &rows).is_none()
            }
            Dialog::Resign => match dialogs::resign(ctx, i18n) {
                None => true,
                Some(answer) => {
                    if let (Ok(()), Some(versus)) = (answer, &mut self.versus) {
                        versus.resign(&mut self.game, Instant::now());
                    }
                    false
                }
            },
            Dialog::Games(source, entries) => match dialogs::games(ctx, i18n, entries) {
                None => true,
                Some(answer) => {
                    if let Ok(index) = answer {
                        self.load_game(source, index);
                    }
                    false
                }
            },
            Dialog::Unsaved(action) => match dialogs::unsaved(
                ctx,
                i18n,
                (
                    self.player_name(Color::White),
                    self.player_name(Color::Black),
                ),
                matches!(action, Action::Quit),
                !self.files.is_busy(),
            ) {
                None => true,
                Some(answer) => {
                    let Dialog::Unsaved(action) = dialog else {
                        return;
                    };
                    match answer {
                        Ok(Unsaved::Save) => self.save(Some(action), ctx),
                        Ok(Unsaved::Discard) => self.perform(action, ctx),
                        Err(_) => {}
                    }
                    ctx.request_repaint();
                    return;
                }
            },
        };
        if open {
            self.dialog = Some(dialog);
        } else {
            ctx.request_repaint();
        }
    }
}

/// Resultado y motivo, para el cuadro de fin de partida.
fn ending_texts(ending: &Ending, i18n: &I18n) -> (String, String) {
    let wins = |winner: Color| i18n.tr(winner.fold_wb("result-white-wins", "result-black-wins"));
    let draw = || i18n.tr("result-draw");
    match ending {
        Ending::Board(Status::Checkmate { winner }) => (wins(*winner), i18n.tr("reason-checkmate")),
        Ending::Board(status) => (draw(), i18n.tr(status_key(*status))),
        Ending::Resigned(loser) => (wins(!*loser), i18n.tr("reason-resignation")),
        Ending::Time(loser) => (wins(!*loser), i18n.tr("reason-time")),
        Ending::TimeDraw => (draw(), i18n.tr("reason-time-draw")),
        Ending::Agreement => (draw(), i18n.tr("reason-agreement")),
        Ending::EngineFailed(error) if error.is_empty() => {
            (i18n.tr("result-interrupted"), i18n.tr("engine-exited"))
        }
        Ending::EngineFailed(error) => (
            i18n.tr("result-interrupted"),
            i18n.tr_with("engine-error", &[("error", error.as_str().into())]),
        ),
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

/// Valor habitual de una pieza, en peones.
fn piece_value(role: Role) -> u32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{play::Side, theme};
    use egui::{Pos2, RawInput};

    /// Aplicación sin ventana, con teclado simulado.
    struct Harness {
        ctx: Context,
        app: App,
    }

    impl Harness {
        fn new() -> Self {
            let ctx = Context::default();
            theme::apply(&ctx);
            let app = App::new(Config::default(), I18n::from_system(Some("en")));
            let mut harness = Self { ctx, app };
            harness.frame(vec![]);
            harness
        }

        fn frame(&mut self, events: Vec<Event>) {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1080.0, 800.0))),
                events,
                ..Default::default()
            };
            self.app.tick(&self.ctx);
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
        }

        fn press(&mut self, shortcut: KeyboardShortcut) {
            let event = |pressed| Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: shortcut.modifiers,
            };
            self.frame(vec![event(true), event(false)]);
            self.frame(vec![]);
        }

        fn command(&mut self, command: Command) {
            self.press(command.shortcut().unwrap());
        }

        fn paste(&mut self, text: &str) {
            self.frame(vec![Event::Paste(text.to_owned())]);
        }

        fn play_e4(&mut self) {
            let from = shakmaty::Square::E2;
            let mv = self.app.game.moves_from(from)[0];
            assert!(self.app.game.play(mv));
        }
    }

    #[test]
    fn paste_fen_pgn_and_garbage() {
        let mut h = Harness::new();
        h.paste(" 4k3/8/8/8/8/8/8/4K2R w K - 0 1\n");
        assert_eq!(h.app.game.moves_from(shakmaty::Square::H1).len(), 9);

        h.paste("1. e4 e5 2. Nf3 *");
        assert!(h.app.notice.is_none() && h.app.game.can_redo());

        h.paste("hola");
        assert!(h.app.notice.as_ref().is_some_and(|n| n.is_error));
        assert!(h.app.game.has_moves());

        h.paste("[White \"A\"]\n\n1. e4 *\n\n[White \"B\"]\n\n1. d4 *");
        assert!(matches!(&h.app.dialog, Some(Dialog::Games(_, e)) if e.len() == 2));
        h.press(plain(Key::Escape));
        assert!(h.app.dialog.is_none());
    }

    #[test]
    fn navigation_shortcuts() {
        let mut h = Harness::new();
        h.paste("1. e4 e5 2. Nf3 *");
        h.command(Command::End);
        assert!(!h.app.game.can_redo());
        h.command(Command::Undo);
        assert!(h.app.game.can_redo());
        h.command(Command::Redo);
        assert!(!h.app.game.can_redo());
        h.command(Command::Start);
        assert!(!h.app.game.can_undo());
        h.command(Command::Next);
        assert!(h.app.game.can_undo());
        let bottom = h.app.board.bottom();
        h.command(Command::Flip);
        assert_eq!(h.app.board.bottom(), !bottom);
    }

    #[test]
    fn unsaved_changes_are_not_lost_without_asking() {
        let mut h = Harness::new();
        h.play_e4();
        h.command(Command::New);
        assert!(matches!(h.app.dialog, Some(Dialog::Unsaved(Action::New))));
        h.press(plain(Key::Escape));
        assert!(h.app.dialog.is_none() && h.app.game.has_moves());

        // Una partida recién cargada no tiene cambios.
        h.app.saved_revision = h.app.game.revision();
        h.command(Command::New);
        assert!(h.app.dialog.is_none() && !h.app.game.has_moves());
    }

    #[test]
    fn play_dialog_starts_and_a_broken_engine_is_reported() {
        let mut h = Harness::new();
        h.app.config.engine = "/no/existe".to_owned();
        h.command(Command::Play);
        assert!(matches!(h.app.dialog, Some(Dialog::Play(_))));
        // El resto de atajos no actúa con un diálogo abierto.
        h.command(Command::Settings);
        assert!(matches!(h.app.dialog, Some(Dialog::Play(_))));

        // Sin pasar por `Enter`, que guardaría los ajustes del usuario.
        h.app.dialog = None;
        let settings = Settings {
            side: Side::Black,
            ..h.app.config.play
        };
        h.app.config.play = settings;
        h.app.start_match(settings, false, &h.ctx.clone());
        h.frame(vec![]);
        let ending = h.app.versus.as_ref().and_then(Match::ending);
        assert!(matches!(ending, Some(Ending::EngineFailed(_))));
        assert_eq!(h.app.board.bottom(), Color::Black);
    }

    #[test]
    fn editor_keeps_the_game_until_it_is_accepted() {
        let mut h = Harness::new();
        h.play_e4();
        let ctx = h.ctx.clone();
        h.command(Command::Edit);
        assert!(h.app.editor.is_some());
        // Sin cambios, la partida sigue igual.
        h.app.finish_edit(After::Nothing, &ctx);
        assert!(h.app.editor.is_none() && h.app.game.has_moves());

        h.command(Command::Edit);
        h.paste("no es un fen");
        assert!(h.app.notice.as_ref().is_some_and(|n| n.is_error));
        h.paste("8/8/8/8/8/8/8/K7 w - - 0 1");
        h.app.finish_edit(After::Play, &ctx);
        assert!(h.app.dialog.is_none() && h.app.editor.is_some());
        h.command(Command::New);
        assert!(h.app.editor.is_some() && h.app.dialog.is_none());

        // Hay jugadas sin guardar: pregunta, y al cancelar se sigue editando.
        h.paste("4k3/8/8/8/8/8/8/4K2R w K - 0 1");
        h.app.finish_edit(After::Play, &ctx);
        assert!(matches!(h.app.dialog, Some(Dialog::Unsaved(_))));
        h.press(plain(Key::Escape));
        assert!(h.app.editor.is_some() && h.app.game.has_moves());

        h.app.saved_revision = h.app.game.revision();
        h.app.finish_edit(After::Play, &ctx);
        assert!(h.app.editor.is_none());
        assert_eq!(h.app.game.fen(), "4k3/8/8/8/8/8/8/4K2R w K - 0 1");
        assert!(matches!(&h.app.dialog, Some(Dialog::Play(form)) if form.from_current));
    }

    #[test]
    fn review_reports_a_broken_engine() {
        let mut h = Harness::new();
        h.command(Command::Review);
        assert!(
            h.app.dialog.is_none(),
            "sin jugadas no hay nada que revisar"
        );
        h.play_e4();
        h.command(Command::Review);
        assert!(matches!(h.app.dialog, Some(Dialog::Review(_))));
        h.app.dialog = None;
        h.app.config.engine = "/no/existe".to_owned();
        let ctx = h.ctx.clone();
        h.app.start_review(h.app.config.review, &ctx);
        h.frame(vec![]);
        assert!(h.app.review.is_some() && !h.app.is_reviewing());
        h.app.set_game(Game::new());
        assert!(h.app.review.is_none());
    }

    #[test]
    fn follows_the_desktop_theme_only_when_asked() {
        let mut h = Harness::new();
        let (sender, receiver) = std::sync::mpsc::channel();
        h.app.palette_changes = Some(receiver);
        let nord = system_theme::tests::sample("nord");
        let latte = system_theme::tests::sample("latte");
        let panel = |h: &Harness| h.ctx.global_style().visuals.panel_fill;
        for palette in [nord, latte] {
            sender.send(palette).unwrap();
            h.frame(vec![]);
            h.frame(vec![]);
            assert_eq!(panel(&h), palette.base);
        }
        h.app.config.theme = egui::ThemePreference::Dark;
        sender.send(nord).unwrap();
        h.frame(vec![]);
        h.frame(vec![]);
        assert_eq!(panel(&h), egui::Visuals::dark().panel_fill);
    }

    /// Con el motor real; se omite si no está instalado.
    #[test]
    fn practices_an_endgame_until_mate() {
        if !Path::new(crate::config::DEFAULT_ENGINE).exists() {
            eprintln!("omitida: no hay motor");
            return;
        }
        let mut h = Harness::new();
        h.command(Command::Practice);
        assert!(matches!(h.app.dialog, Some(Dialog::Endgames)));
        h.app.dialog = None;
        let ctx = h.ctx.clone();
        h.app.perform(Action::Practice(0), &ctx);
        h.frame(vec![]);
        assert!(h.app.is_playing() && h.app.config.play == Settings::default());

        // Torres en escalera: Th7, el rey se mueve por la octava y Ta8 es mate.
        for (from, to) in [("h1", "h7"), ("a1", "a8")] {
            let (from, to) = (from.parse().unwrap(), to.parse().unwrap());
            let start = Instant::now();
            while !h.app.versus.as_ref().unwrap().can_move(&h.app.game) {
                assert!(start.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(10));
                h.frame(vec![]);
            }
            let moves = h.app.game.moves_from(from);
            let mv = moves.into_iter().find(|mv| mv.to() == to).unwrap();
            let versus = h.app.versus.as_mut().unwrap();
            assert!(versus.human_move(&mut h.app.game, mv, Instant::now()));
        }
        // Sin pasar por `tick`, que guardaría los ajustes del usuario.
        assert!(h.app.record_practice());
        assert_eq!(h.app.config.solved, ["ladder"]);
        assert!(!h.app.record_practice(), "solo se apunta una vez");
        h.frame(vec![]);
        assert!(!h.app.is_modified());
        // Al analizarla, las jugadas nuevas sí cuentan como cambios.
        h.app.leave_match();
        assert!(!h.app.is_modified());
        h.app.game.touch();
        assert!(h.app.is_modified());
    }

    #[test]
    fn every_dialog_draws() {
        let mut h = Harness::new();
        h.command(Command::Settings);
        h.frame(vec![]);
        assert!(matches!(h.app.dialog, Some(Dialog::Settings(_))));
        for dialog in [Dialog::Shortcuts, Dialog::Resign, Dialog::Endgames] {
            h.app.dialog = Some(dialog);
            h.frame(vec![]);
            assert!(h.app.dialog.is_some());
        }
    }

    #[test]
    fn suggested_file_name() {
        let mut game = Game::new();
        assert_eq!(file_name(&game), "ajedrez.pgn");
        game.set_header("White", "Pérez, Ana");
        game.set_header("Black", "../x");
        assert_eq!(file_name(&game), "Pérez__Ana-___x.pgn");
    }
}
