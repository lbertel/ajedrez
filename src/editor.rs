//! Editor de posición: paleta, tablero libre y validación.

use std::num::NonZeroU32;

use eframe::egui::{
    self, Color32, ComboBox, CursorIcon, Grid, Id, LayerId, Order, PointerButton, Pos2, Rect,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use shakmaty::{
    Bitboard, Board, CastlingMode, CastlingSide, Chess, Color, File, FromSetup, Piece, Position,
    PositionError, PositionErrorKinds, Rank, Role, Setup, Square,
};

use crate::{
    board::{Layout, board_area, paint_coordinates, paint_squares},
    i18n::I18n,
    pieces::Pieces,
    theme::{BoardColors, primary_button, secondary},
};

const PALETTE: [Role; 6] = [
    Role::King,
    Role::Queen,
    Role::Rook,
    Role::Bishop,
    Role::Knight,
    Role::Pawn,
];
const PALETTE_CELL: f32 = 46.0;

/// Lo que hace un clic en el tablero. Arrastrar una pieza siempre la mueve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Move,
    Erase,
    Place(Piece),
}

struct Drag {
    piece: Piece,
    /// `None` si viene de la paleta.
    from: Option<Square>,
}

/// Qué hacer con la posición al terminar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    Nothing,
    Analyze,
    Play,
}

pub enum EditorResponse {
    None,
    Flip,
    CopyFen,
    Cancel,
    Finish(After),
}

pub struct Editor {
    board: Board,
    turn: Color,
    /// Torres con derecho a enroque. Solo cuentan las que están en su sitio, con su rey.
    castling: Bitboard,
    ep_square: Option<Square>,
    tool: Tool,
    drag: Option<Drag>,
    /// Figuras al tamaño de la paleta; las del tablero son de otro tamaño.
    palette: Pieces,
    pieces: Pieces,
    /// El análisis estaba activo al empezar a editar.
    pub resume_analysis: bool,
}

impl Editor {
    pub fn new(setup: &Setup) -> Self {
        let mut editor = Self {
            board: Board::empty(),
            turn: Color::White,
            castling: Bitboard::EMPTY,
            ep_square: None,
            tool: Tool::Move,
            drag: None,
            palette: Pieces::default(),
            pieces: Pieces::default(),
            resume_analysis: false,
        };
        editor.load(setup);
        editor
    }

    /// Sustituye la posición; puede no ser válida.
    pub fn load(&mut self, setup: &Setup) {
        self.board = setup.board.clone();
        self.turn = setup.turn;
        self.castling = setup.castling_rights;
        self.ep_square = setup.ep_square;
        self.changed();
    }

    /// Hay que llamarla después de cada cambio: quita la casilla al paso si ya no sirve.
    fn changed(&mut self) {
        let candidates = self.ep_candidates();
        self.ep_square = self.ep_square.filter(|sq| candidates.contains(sq));
    }

    fn can_castle(&self, rook: Square) -> bool {
        let color = Color::from_white(rook.rank() == Rank::First);
        let king = Square::from_coords(File::E, rook.rank());
        self.board.piece_at(rook) == Some(color.rook())
            && self.board.piece_at(king) == Some(color.king())
    }

    /// Casillas donde el bando que mueve podría capturar al paso.
    fn ep_candidates(&self) -> Vec<Square> {
        // Fila de llegada, y sentido en que ha avanzado el peón rival.
        let (rank, step) = self.turn.fold_wb((Rank::Sixth, -8), (Rank::Third, 8));
        let is_empty = |sq| self.board.piece_at(sq).is_none();
        File::ALL
            .into_iter()
            .map(|file| Square::from_coords(file, rank))
            .filter(|&target| {
                let (Some(pawn), Some(origin)) = (target.offset(step), target.offset(-step)) else {
                    return false;
                };
                let has_capturer = [-1, 1].into_iter().any(|side| {
                    pawn.file().offset(side).is_some_and(|file| {
                        let square = Square::from_coords(file, pawn.rank());
                        self.board.piece_at(square) == Some(self.turn.pawn())
                    })
                });
                is_empty(target)
                    && is_empty(origin)
                    && self.board.piece_at(pawn) == Some((!self.turn).pawn())
                    && has_capturer
            })
            .collect()
    }

    /// La posición, o las claves de texto de los problemas que impiden usarla.
    pub fn position(&self) -> Result<Chess, Vec<&'static str>> {
        let setup = Setup {
            board: self.board.clone(),
            turn: self.turn,
            castling_rights: self
                .castling
                .into_iter()
                .filter(|&rook| self.can_castle(rook))
                .collect(),
            ep_square: self.ep_square,
            halfmoves: 0,
            fullmoves: NonZeroU32::MIN,
            ..Setup::empty()
        };
        let error = match Chess::from_setup(setup, CastlingMode::Standard)
            .or_else(PositionError::ignore_invalid_ep_square)
        {
            Ok(position) => return Ok(position),
            Err(err) => err.kinds(),
        };
        let kings = PositionErrorKinds::EMPTY_BOARD
            | PositionErrorKinds::MISSING_KING
            | PositionErrorKinds::TOO_MANY_KINGS;
        let mut problems: Vec<_> = [
            (kings, "edit-error-kings"),
            (PositionErrorKinds::PAWNS_ON_BACKRANK, "edit-error-pawns"),
            (PositionErrorKinds::OPPOSITE_CHECK, "edit-error-check"),
            (
                PositionErrorKinds::IMPOSSIBLE_CHECK,
                "edit-error-impossible-check",
            ),
            (PositionErrorKinds::TOO_MUCH_MATERIAL, "edit-error-material"),
        ]
        .into_iter()
        .filter_map(|(kinds, key)| error.intersects(kinds).then_some(key))
        .collect();
        if problems.is_empty() {
            problems.push("error-position");
        }
        Err(problems)
    }

    // Tablero

    pub fn show_board(&mut self, ui: &mut Ui, flipped: bool) {
        let area = board_area(ui, 0.0);
        let layout = Layout { area, flipped };
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let (pointer, origin, down) = ui.input(|i| {
            let p = &i.pointer;
            (p.latest_pos(), p.press_origin(), p.primary_down())
        });
        let at = |pos: Option<Pos2>| pos.and_then(|p| layout.square_at(p));

        if response.drag_started_by(PointerButton::Primary) {
            self.drag = at(origin).and_then(|from| {
                let piece = self.board.piece_at(from)?;
                Some(Drag {
                    piece,
                    from: Some(from),
                })
            });
        } else if response.clicked() {
            if let Some(square) = at(response.interact_pointer_pos()) {
                self.click(square);
            }
        } else if response.secondary_clicked()
            && let Some(square) = at(response.interact_pointer_pos())
        {
            self.board.discard_piece_at(square);
            self.changed();
        }
        // El arrastre puede venir de la paleta, así que se mira el botón y no `response`.
        if !down && let Some(drag) = self.drag.take() {
            self.drop_piece(&drag, at(pointer));
        }

        self.pieces.prepare(ui.ctx(), layout.square_size());
        let painter = ui.painter_at(area);
        paint_squares(&painter, &layout);
        paint_coordinates(&painter, &layout);
        let dragged = self.drag.as_ref().and_then(|drag| drag.from);
        for (square, piece) in self.board.clone() {
            if dragged != Some(square) {
                self.pieces.paint(&painter, layout.rect(square), piece);
            }
        }

        if let (Some(drag), Some(pointer)) = (&self.drag, pointer) {
            // Por encima de todo: puede cruzar del panel al tablero.
            let layer = LayerId::new(Order::Tooltip, Id::unique("dragged-piece"));
            let size = Vec2::splat(layout.square_size());
            let rect = Rect::from_center_size(pointer, size);
            let painter = ui.ctx().layer_painter(layer);
            self.pieces.paint(&painter, rect, drag.piece);
            ui.set_cursor_icon(CursorIcon::Grabbing);
        } else if let Some(square) = at(response.hover_pos()) {
            ui.set_cursor_icon(match self.tool {
                Tool::Move if self.board.piece_at(square).is_some() => CursorIcon::Grab,
                Tool::Move => CursorIcon::Default,
                Tool::Erase | Tool::Place(_) => CursorIcon::PointingHand,
            });
        }
    }

    fn click(&mut self, square: Square) {
        match self.tool {
            Tool::Move => return,
            // Un segundo clic con la misma pieza la quita.
            Tool::Place(piece) if self.board.piece_at(square) != Some(piece) => {
                self.board.set_piece_at(square, piece);
            }
            Tool::Erase | Tool::Place(_) => self.board.discard_piece_at(square),
        }
        self.changed();
    }

    /// Fuera del tablero (`to` es `None`) la pieza se quita.
    fn drop_piece(&mut self, drag: &Drag, to: Option<Square>) {
        if let Some(from) = drag.from {
            self.board.discard_piece_at(from);
        }
        if let Some(to) = to {
            self.board.set_piece_at(to, drag.piece);
        }
        self.changed();
    }

    // Panel

    pub fn show_panel(&mut self, ui: &mut Ui, i18n: &I18n) -> EditorResponse {
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| self.panel(ui, i18n))
            .inner
    }

    fn panel(&mut self, ui: &mut Ui, i18n: &I18n) -> EditorResponse {
        let mut response = EditorResponse::None;
        ui.heading(i18n.tr("edit-title"));
        ui.add_space(4.0);
        self.show_palette(ui);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tool, Tool::Move, i18n.tr("edit-tool-move"));
            ui.selectable_value(&mut self.tool, Tool::Erase, i18n.tr("edit-tool-erase"));
        });
        ui.label(secondary(ui, i18n.tr("edit-hint")));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(i18n.tr("edit-initial")).clicked() {
                self.load(&Setup::initial());
            }
            if ui.button(i18n.tr("edit-clear")).clicked() {
                self.load(&Setup::empty());
            }
            if ui.button(i18n.tr("action-flip")).clicked() {
                response = EditorResponse::Flip;
            }
        });
        ui.separator();
        Grid::new("editor")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| self.fields(ui, i18n));
        ui.separator();

        let position = self.position();
        if let Err(problems) = &position {
            for key in problems {
                ui.colored_label(ui.visuals().error_fg_color, i18n.tr(key));
            }
            ui.add_space(4.0);
        }
        let valid = position.is_ok();
        // Con mate o ahogado no hay nada que jugar ni que analizar.
        let playable = position.is_ok_and(|position| !position.is_game_over());
        ui.horizontal_wrapped(|ui| {
            let done = primary_button(ui, i18n.tr("action-done"));
            if ui.add_enabled(valid, done).clicked() {
                response = EditorResponse::Finish(After::Nothing);
            }
            for (enabled, key, answer) in [
                (
                    playable,
                    "action-analyze",
                    EditorResponse::Finish(After::Analyze),
                ),
                (playable, "action-play", EditorResponse::Finish(After::Play)),
                (valid, "action-copy-fen", EditorResponse::CopyFen),
                (true, "action-cancel", EditorResponse::Cancel),
            ] {
                let button = egui::Button::new(i18n.tr(key));
                if ui.add_enabled(enabled, button).clicked() {
                    response = answer;
                }
            }
        });
        response
    }

    fn show_palette(&mut self, ui: &mut Ui) {
        self.palette.prepare(ui.ctx(), PALETTE_CELL);
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for color in [Color::White, Color::Black] {
            ui.horizontal(|ui| {
                for role in PALETTE {
                    let piece = role.of(color);
                    let size = Vec2::splat(PALETTE_CELL);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
                    if response.clicked() {
                        self.tool = Tool::Place(piece);
                    }
                    if response.drag_started_by(PointerButton::Primary) {
                        self.drag = Some(Drag { piece, from: None });
                    }
                    let painter = ui.painter();
                    // Fondo de casilla clara: se ven bien los dos colores en ambos temas.
                    painter.rect_filled(rect, 4.0, BoardColors::get(ui.ctx()).light);
                    let accent = ui.visuals().selection.bg_fill;
                    if self.tool == Tool::Place(piece) {
                        let stroke = Stroke::new(3.0, accent);
                        painter.rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);
                    } else if response.hovered() {
                        let stroke = Stroke::new(1.0, Color32::from_gray(0x60));
                        painter.rect_stroke(rect, 4.0, stroke, StrokeKind::Inside);
                    }
                    self.palette.paint(painter, rect, piece);
                    response.on_hover_cursor(CursorIcon::PointingHand);
                }
            });
        }
        ui.reset_style();
    }

    fn fields(&mut self, ui: &mut Ui, i18n: &I18n) {
        ui.label(i18n.tr("edit-turn"));
        let turn = self.turn;
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.turn, Color::White, i18n.tr("side-white"));
            ui.radio_value(&mut self.turn, Color::Black, i18n.tr("side-black"));
        });
        if turn != self.turn {
            self.changed();
        }
        ui.end_row();

        for (color, key) in [
            (Color::White, "edit-castling-white"),
            (Color::Black, "edit-castling-black"),
        ] {
            ui.label(i18n.tr(key));
            ui.horizontal(|ui| {
                for (side, text) in [
                    (CastlingSide::KingSide, "O-O"),
                    (CastlingSide::QueenSide, "O-O-O"),
                ] {
                    let file = if side.is_king_side() {
                        File::H
                    } else {
                        File::A
                    };
                    let rank = color.fold_wb(Rank::First, Rank::Eighth);
                    let rook = Square::from_coords(file, rank);
                    let available = self.can_castle(rook);
                    let mut checked = available && self.castling.contains(rook);
                    let checkbox = egui::Checkbox::new(&mut checked, text);
                    let response = ui
                        .add_enabled(available, checkbox)
                        .on_disabled_hover_text(i18n.tr("edit-castling-disabled"));
                    if response.changed() {
                        self.castling.toggle(rook);
                    }
                }
            });
            ui.end_row();
        }

        ui.label(i18n.tr("edit-en-passant"));
        let candidates = self.ep_candidates();
        let none = i18n.tr("edit-en-passant-none");
        let selected = self
            .ep_square
            .map_or_else(|| none.clone(), |square| square.to_string());
        ui.add_enabled_ui(!candidates.is_empty(), |ui| {
            ComboBox::from_id_salt("en-passant")
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.ep_square, None, none);
                    for square in candidates {
                        let text = square.to_string();
                        ui.selectable_value(&mut self.ep_square, Some(square), text);
                    }
                })
                .response
                .on_disabled_hover_text(i18n.tr("edit-en-passant-disabled"));
        });
        ui.end_row();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, Modifiers, RawInput, pos2};
    use shakmaty::{EnPassantMode, fen::Fen};

    fn editor(fen: &str) -> Editor {
        Editor::new(fen.parse::<Fen>().unwrap().as_setup())
    }

    fn fen(editor: &Editor) -> String {
        let position = editor.position().unwrap();
        Fen::from_position(&position, EnPassantMode::Legal).to_string()
    }

    #[test]
    fn initial_position_is_unchanged() {
        let editor = Editor::new(&Setup::initial());
        assert_eq!(editor.position(), Ok(Chess::default()));
    }

    #[test]
    fn problems_are_explained() {
        for (fen, problem) in [
            ("8/8/8/8/8/8/8/8 w - -", "edit-error-kings"),
            ("4k3/8/8/8/8/8/8/3KK3 w - -", "edit-error-kings"),
            ("4k2P/8/8/8/8/8/8/4K3 w - -", "edit-error-pawns"),
            ("4k3/8/8/8/8/8/8/K3R3 w - -", "edit-error-check"),
            (
                "4k3/8/8/8/8/QQQQQQQQ/QQQQQQQQ/4K3 w - -",
                "edit-error-material",
            ),
        ] {
            let problems = editor(fen).position().unwrap_err();
            assert!(problems.contains(&problem), "{fen}: {problems:?}");
        }
        assert!(editor("4k3/8/8/8/8/8/8/K3R3 b - -").position().is_ok());
    }

    #[test]
    fn castling_needs_king_and_rook_at_home() {
        let mut e = editor("r3k2r/8/8/8/8/8/8/R3K2R w KQkq -");
        e.board.discard_piece_at(Square::H1);
        assert_eq!(fen(&e), "r3k2r/8/8/8/8/8/8/R3K3 w Qkq - 0 1");
        e.board.discard_piece_at(Square::E8);
        e.board.set_piece_at(Square::D8, Color::Black.king());
        assert_eq!(fen(&e), "r2k3r/8/8/8/8/8/8/R3K3 w Q - 0 1");
    }

    #[test]
    fn en_passant_candidates_follow_the_board() {
        let mut e = editor("4k3/8/8/3pP3/8/8/8/4K3 w - d6");
        assert_eq!(e.ep_candidates(), [Square::D6]);
        assert!(fen(&e).contains(" d6 "));
        e.turn = Color::Black;
        e.changed();
        assert_eq!(e.ep_square, None);

        let e = editor("4k3/8/8/8/6pP/8/8/4K3 b - -");
        assert_eq!(e.ep_candidates(), [Square::H3]);
    }

    /// Tablero de 800×800 manejado con el ratón.
    struct Harness {
        ctx: egui::Context,
        editor: Editor,
        time: f64,
    }

    impl Harness {
        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.1;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let editor = &mut self.editor;
            let mut output = self.ctx.run_ui(input, |ui| editor.show_board(ui, false));
            output.textures_delta.clear();
        }

        fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, square: Square, button: PointerButton) {
            self.button(center(square), button, true);
            self.button(center(square), button, false);
        }

        fn drag(&mut self, from: Square, to: Pos2) {
            self.button(center(from), PointerButton::Primary, true);
            self.frame(vec![Event::PointerMoved(to)]);
            self.button(to, PointerButton::Primary, false);
        }
    }

    fn center(square: Square) -> Pos2 {
        let (x, y) = (square.file().to_u32(), 7 - square.rank().to_u32());
        pos2(x as f32 * 100.0 + 50.0, y as f32 * 100.0 + 50.0)
    }

    #[test]
    fn mouse_places_moves_and_removes() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::theme::fonts());
        let mut h = Harness {
            ctx,
            editor: Editor::new(&Setup::empty()),
            time: 0.0,
        };
        let queen = Color::White.queen();
        h.frame(vec![]);
        h.click(Square::D4, PointerButton::Primary);
        assert_eq!(h.editor.board.piece_at(Square::D4), None);

        h.editor.tool = Tool::Place(queen);
        h.click(Square::D4, PointerButton::Primary);
        assert_eq!(h.editor.board.piece_at(Square::D4), Some(queen));
        h.click(Square::D4, PointerButton::Primary);
        assert_eq!(h.editor.board.piece_at(Square::D4), None);

        h.click(Square::A1, PointerButton::Primary);
        h.drag(Square::A1, center(Square::H8));
        assert_eq!(h.editor.board.piece_at(Square::A1), None);
        assert_eq!(h.editor.board.piece_at(Square::H8), Some(queen));
        h.click(Square::H8, PointerButton::Secondary);
        assert_eq!(h.editor.board, Board::empty());

        // Fuera del tablero se quita.
        h.click(Square::A1, PointerButton::Primary);
        h.drag(Square::A1, pos2(900.0, 900.0));
        assert_eq!(h.editor.board, Board::empty());

        // Desde la paleta.
        h.button(pos2(-50.0, 50.0), PointerButton::Primary, true);
        h.editor.drag = Some(Drag {
            piece: queen,
            from: None,
        });
        h.button(center(Square::C3), PointerButton::Primary, false);
        assert_eq!(h.editor.board.piece_at(Square::C3), Some(queen));
    }
}
