//! Tablero: dibujo y entrada con el ratón (arrastrar o dos clics).

use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Key, Modifiers, Painter, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, vec2,
};
use shakmaty::{Color, File, Move, Position, Rank, Role, Square};

use crate::{
    game::{Game, destination},
    pieces::Pieces,
    theme::BoardColors,
};

const LAST_MOVE: Color32 = Color32::from_rgba_unmultiplied_const(0xc8, 0xc8, 0x20, 0x70);
const SELECTED: Color32 = Color32::from_rgba_unmultiplied_const(0x30, 0x90, 0x40, 0x90);
const CHECK: Color32 = Color32::from_rgba_unmultiplied_const(0xe0, 0x20, 0x20, 0xa0);
const TARGET: Color32 = Color32::from_rgba_unmultiplied_const(0x18, 0x60, 0x28, 0x90);
const DIM: Color32 = Color32::from_black_alpha(0x80);

const PROMOTIONS: [Role; 4] = [Role::Queen, Role::Knight, Role::Rook, Role::Bishop];

const BAR_WHITE: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
const BAR_BLACK: Color32 = Color32::from_rgb(0x40, 0x40, 0x40);
const BAR_WIDTH: f32 = 16.0;
const BAR_GAP: f32 = 6.0;
/// Lo que ocupa la barra de ventaja a la izquierda del tablero.
pub const BAR_SPACE: f32 = BAR_WIDTH + BAR_GAP;

/// Lo que se añade al tablero según el modo.
#[derive(Default)]
pub struct Overlay {
    /// No se pueden mover piezas.
    pub locked: bool,
    /// Parte de la barra de ventaja que corresponde a las blancas; `None` para ocultarla.
    pub white_share: Option<f32>,
    pub arrow: Option<(Square, Square)>,
}

#[derive(Default)]
pub struct BoardView {
    flipped: bool,
    selected: Option<Square>,
    /// Pieza que se está arrastrando.
    dragging: Option<Square>,
    /// Coronación pendiente de elegir pieza: origen y destino del peón.
    promoting: Option<(Square, Square)>,
    pieces: Pieces,
}

impl BoardView {
    pub fn flip(&mut self) {
        self.flipped = !self.flipped;
    }

    /// Pone abajo al bando `color`.
    pub fn show_from(&mut self, color: Color) {
        self.flipped = color.is_black();
    }

    /// Bando que se ve abajo.
    pub fn bottom(&self) -> Color {
        Color::from_black(self.flipped)
    }

    /// Olvida la selección; hay que llamarla cuando la posición cambia desde fuera.
    pub fn reset(&mut self) {
        self.selected = None;
        self.dragging = None;
        self.promoting = None;
    }

    /// Dibuja el tablero en el espacio disponible y devuelve la jugada elegida, si la hay.
    pub fn show(&mut self, ui: &mut Ui, game: &Game, overlay: &Overlay) -> Option<Move> {
        let bar = overlay.white_share.map_or(0.0, |_| BAR_SPACE);
        let area = board_area(ui, bar);
        if overlay.locked {
            self.reset();
        }
        let sense = if overlay.locked {
            Sense::hover()
        } else {
            Sense::click_and_drag()
        };
        let response = ui.allocate_rect(area, sense);
        let layout = Layout {
            area,
            flipped: self.flipped,
        };
        let pointer = response.interact_pointer_pos();
        let at_pointer = pointer.and_then(|p| layout.square_at(p));

        let mut chosen = None;
        if self.promoting.is_some() {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.reset();
            } else if response.clicked() {
                chosen = self.click_promotion(game, at_pointer);
            }
        } else if response.drag_started() {
            let origin = ui.input(|i| i.pointer.press_origin());
            let from = origin.and_then(|p| layout.square_at(p));
            self.dragging = from.filter(|&sq| is_own_piece(game, sq));
            self.selected = self.dragging;
        } else if response.drag_stopped() {
            // Si se suelta en una casilla no válida, la pieza sigue seleccionada.
            if let (Some(from), Some(to)) = (self.dragging.take(), at_pointer) {
                chosen = self.try_move(game, from, to);
            }
        } else if response.clicked() {
            chosen = self.click(game, at_pointer);
        }
        if chosen.is_some() {
            self.reset();
        }

        if response.hovered() || self.dragging.is_some() {
            let hovered = response.hover_pos().and_then(|p| layout.square_at(p));
            if self.dragging.is_some() {
                ui.set_cursor_icon(CursorIcon::Grabbing);
            } else if !overlay.locked
                && self.promoting.is_none()
                && hovered.is_some_and(|sq| is_own_piece(game, sq))
            {
                ui.set_cursor_icon(CursorIcon::Grab);
            }
        }

        if let Some(share) = overlay.white_share {
            paint_bar(ui.painter(), &layout, share);
        }
        self.pieces.prepare(ui.ctx(), layout.square_size());
        self.paint(&ui.painter_at(area), &layout, game, overlay, pointer);
        chosen
    }

    fn click(&mut self, game: &Game, square: Option<Square>) -> Option<Move> {
        let square = square?;
        if let Some(from) = self.selected {
            let mv = self.try_move(game, from, square);
            if mv.is_some() || self.promoting.is_some() {
                return mv;
            }
        }
        // Un segundo clic en la misma pieza la deselecciona.
        self.selected =
            (self.selected != Some(square) && is_own_piece(game, square)).then_some(square);
        None
    }

    /// Devuelve la jugada, o abre el selector si es una coronación.
    fn try_move(&mut self, game: &Game, from: Square, to: Square) -> Option<Move> {
        let mv = game
            .moves_from(from)
            .into_iter()
            .find(|&m| destination(m) == to)?;
        if mv.promotion().is_some() {
            self.promoting = Some((from, to));
            return None;
        }
        Some(mv)
    }

    fn click_promotion(&mut self, game: &Game, square: Option<Square>) -> Option<Move> {
        let (from, to) = self.promoting?;
        let role = promotion_squares(to).find(|(sq, _)| Some(*sq) == square);
        // Un clic fuera del selector cancela la jugada.
        self.reset();
        let (_, role) = role?;
        game.moves_from(from)
            .into_iter()
            .find(|m| destination(*m) == to && m.promotion() == Some(role))
    }

    fn paint(
        &self,
        painter: &Painter,
        layout: &Layout,
        game: &Game,
        overlay: &Overlay,
        pointer: Option<Pos2>,
    ) {
        let pos = game.position();
        let size = layout.square_size();

        paint_squares(painter, layout);
        if let Some(mv) = game.last_move() {
            for square in [mv.from(), Some(destination(mv))].into_iter().flatten() {
                painter.rect_filled(layout.rect(square), 0.0, LAST_MOVE);
            }
        }
        if let Some(king) = pos.board().king_of(pos.turn()).filter(|_| pos.is_check()) {
            painter.rect_filled(layout.rect(king), 0.0, CHECK);
        }
        if let Some(square) = self.selected {
            painter.rect_filled(layout.rect(square), 0.0, SELECTED);
        }
        paint_coordinates(painter, layout);

        for (square, piece) in pos.board().clone() {
            if self.dragging != Some(square) {
                self.pieces.paint(painter, layout.rect(square), piece);
            }
        }

        if let Some(from) = self.selected.filter(|_| self.promoting.is_none()) {
            for mv in game.moves_from(from) {
                let center = layout.rect(destination(mv)).center();
                if mv.is_capture() {
                    let stroke = Stroke::new(size * 0.07, TARGET);
                    painter.circle_stroke(center, size * 0.44, stroke);
                } else if mv.promotion().is_none_or(|role| role == Role::Queen) {
                    painter.circle_filled(center, size * 0.15, TARGET);
                }
            }
        }

        if let Some((from, to)) = overlay.arrow {
            paint_arrow(painter, layout, from, to);
        }

        if let Some((_, to)) = self.promoting {
            painter.rect_filled(layout.area, 0.0, DIM);
            for (square, role) in promotion_squares(to) {
                let rect = layout.rect(square);
                let colors = BoardColors::get(painter.ctx());
                painter.rect_filled(rect, 0.0, colors.light);
                let stroke = Stroke::new(1.0, colors.dark);
                painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
                self.pieces.paint(painter, rect, role.of(pos.turn()));
            }
        }

        if let (Some(from), Some(pointer)) = (self.dragging, pointer)
            && let Some(piece) = pos.board().piece_at(from)
        {
            self.pieces.paint(
                painter,
                Rect::from_center_size(pointer, Vec2::splat(size)),
                piece,
            );
        }
    }
}

fn is_own_piece(game: &Game, square: Square) -> bool {
    let pos = game.position();
    !game.status().is_over() && pos.board().color_at(square) == Some(pos.turn())
}

/// Casillas del selector de coronación: desde la de llegada hacia el centro.
fn promotion_squares(to: Square) -> impl Iterator<Item = (Square, Role)> {
    let step = if to.rank() == Rank::Eighth { -8 } else { 8 };
    PROMOTIONS
        .into_iter()
        .enumerate()
        .filter_map(move |(i, role)| Some((to.offset(step * i as i32)?, role)))
}

/// Cuadrado más grande que cabe en el espacio disponible, centrado y dejando `left`
/// puntos libres a su izquierda.
pub fn board_area(ui: &Ui, left: f32) -> Rect {
    let available = ui.available_size() - vec2(left, 0.0);
    let side = available.min_elem().max(80.0);
    let area = Rect::from_center_size(
        ui.available_rect_before_wrap().center() + vec2(left / 2.0, 0.0),
        Vec2::splat((side / 8.0).floor() * 8.0),
    );
    // Alineado con los píxeles, para que las piezas se vean nítidas.
    let scale = ui.pixels_per_point();
    let min = (area.min.to_vec2() * scale).round() / scale;
    Rect::from_min_size(min.to_pos2(), area.size())
}

/// Correspondencia entre las casillas y la pantalla.
pub struct Layout {
    pub area: Rect,
    pub flipped: bool,
}

impl Layout {
    pub fn square_size(&self) -> f32 {
        self.area.width() / 8.0
    }

    fn square(&self, column: u32, row: u32) -> Square {
        let square = Square::from_coords(File::new(column), Rank::new(7 - row));
        if self.flipped {
            square.rotate_180()
        } else {
            square
        }
    }

    pub fn square_at(&self, pos: Pos2) -> Option<Square> {
        let p = (pos - self.area.min) / self.square_size();
        let inside = (0.0..8.0).contains(&p.x) && (0.0..8.0).contains(&p.y);
        inside.then(|| self.square(p.x as u32, p.y as u32))
    }

    pub fn rect(&self, square: Square) -> Rect {
        let square = if self.flipped {
            square.rotate_180()
        } else {
            square
        };
        let (column, row) = (square.file().to_u32(), 7 - square.rank().to_u32());
        let size = self.square_size();
        Rect::from_min_size(
            self.area.min + vec2(column as f32, row as f32) * size,
            Vec2::splat(size),
        )
    }
}

/// Barra vertical a la izquierda del tablero, con las blancas en el lado en que juegan.
fn paint_bar(painter: &Painter, layout: &Layout, white_share: f32) {
    let right = layout.area.left() - BAR_GAP;
    let bar = Rect::from_x_y_ranges(right - BAR_WIDTH..=right, layout.area.y_range());
    let height = bar.height() * white_share;
    let mut white = bar;
    if layout.flipped {
        white.max.y = bar.top() + height;
    } else {
        white.min.y = bar.bottom() - height;
    }
    painter.rect_filled(bar, 0.0, BAR_BLACK);
    painter.rect_filled(white, 0.0, BAR_WHITE);
}

fn paint_arrow(painter: &Painter, layout: &Layout, from: Square, to: Square) {
    let size = layout.square_size();
    let (start, end) = (layout.rect(from).center(), layout.rect(to).center());
    let direction = (end - start).normalized();
    let side = direction.rot90();
    let neck = end - direction * size * 0.4;
    let (shaft, head) = (side * size * 0.07, side * size * 0.2);
    // El asta y la punta se tocan sin superponerse: el color es translúcido.
    let color = BoardColors::get(painter.ctx()).arrow;
    let polygon = |points| painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    polygon(vec![
        start + shaft,
        neck + shaft,
        neck - shaft,
        start - shaft,
    ]);
    polygon(vec![neck + head, end, neck - head]);
}

pub fn paint_squares(painter: &Painter, layout: &Layout) {
    let colors = BoardColors::get(painter.ctx());
    for square in Square::ALL {
        let color = if square.is_light() {
            colors.light
        } else {
            colors.dark
        };
        painter.rect_filled(layout.rect(square), 0.0, color);
    }
}

pub fn paint_coordinates(painter: &Painter, layout: &Layout) {
    let colors = BoardColors::get(painter.ctx());
    let size = layout.square_size();
    let font = FontId::proportional((size * 0.14).round().max(8.0));
    let margin = vec2(size * 0.03, size * 0.01);
    for i in 0..8 {
        for (square, align) in [
            (layout.square(0, i), Align2::LEFT_TOP),
            (layout.square(i, 7), Align2::RIGHT_BOTTOM),
        ] {
            let color = if square.is_light() {
                colors.dark
            } else {
                colors.light
            };
            let label = if align == Align2::LEFT_TOP {
                square.rank().char()
            } else {
                square.file().char()
            };
            let pos = align.pos_in_rect(&layout.rect(square).shrink2(margin));
            painter.text(pos, align, label, font.clone(), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, Event, PointerButton, RawInput, pos2};
    use shakmaty::{CastlingMode, Piece, fen::Fen};

    /// Tablero de 800×800 manejado con eventos de ratón simulados.
    struct Harness {
        ctx: egui::Context,
        view: BoardView,
        game: Game,
        time: f64,
    }

    impl Harness {
        fn new(game: Game) -> Self {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::theme::fonts());
            let mut harness = Self {
                ctx,
                view: BoardView::default(),
                game,
                time: 0.0,
            };
            harness.frame(vec![]);
            harness
        }

        fn from_fen(fen: &str) -> Self {
            let fen: Fen = fen.parse().unwrap();
            Self::new(Game::from_position(
                fen.into_position(CastlingMode::Standard).unwrap(),
            ))
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 0.1;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let (view, game) = (&mut self.view, &mut self.game);
            let mut chosen = None;
            let mut output = self.ctx.run_ui(input, |ui| {
                chosen = chosen.or(view.show(ui, game, &Overlay::default()));
            });
            // Aquí no se dibuja: egui exige descartar las texturas de forma explícita.
            output.textures_delta.clear();
            if let Some(mv) = chosen {
                assert!(game.play(mv));
            }
        }

        fn point(&self, square: Square) -> Pos2 {
            Layout {
                area: Rect::from_min_size(Pos2::ZERO, Vec2::splat(800.0)),
                flipped: self.view.flipped,
            }
            .rect(square)
            .center()
        }

        fn button(&mut self, square: Square, pressed: bool) {
            let pos = self.point(square);
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn click(&mut self, square: Square) {
            self.button(square, true);
            self.button(square, false);
        }

        fn drag(&mut self, from: Square, to: Square) {
            self.button(from, true);
            let pos = self.point(to);
            self.frame(vec![Event::PointerMoved(pos)]);
            self.button(to, false);
        }

        fn piece(&self, square: Square) -> Option<Piece> {
            self.game.position().board().piece_at(square)
        }
    }

    #[test]
    fn two_clicks_move() {
        let mut h = Harness::new(Game::new());
        h.click(Square::E2);
        assert_eq!(h.view.selected, Some(Square::E2));
        h.click(Square::E4);
        assert_eq!(h.piece(Square::E4), Some(Role::Pawn.of(Color::White)));
        assert_eq!(h.view.selected, None);
    }

    #[test]
    fn click_changes_and_clears_selection() {
        let mut h = Harness::new(Game::new());
        h.click(Square::E7);
        assert_eq!(h.view.selected, None);
        h.click(Square::E2);
        h.click(Square::G1);
        assert_eq!(h.view.selected, Some(Square::G1));
        h.click(Square::G1);
        assert_eq!(h.view.selected, None);
    }

    #[test]
    fn drag_moves_and_rejects_illegal() {
        let mut h = Harness::new(Game::new());
        h.drag(Square::G1, Square::G4);
        assert!(!h.game.can_undo());
        h.drag(Square::G1, Square::F3);
        assert_eq!(h.piece(Square::F3), Some(Role::Knight.of(Color::White)));
    }

    #[test]
    fn flipped_board() {
        let mut h = Harness::new(Game::new());
        h.view.flip();
        assert_eq!(h.point(Square::H1), pos2(50.0, 50.0));
        h.drag(Square::E2, Square::E4);
        assert_eq!(h.piece(Square::E4), Some(Role::Pawn.of(Color::White)));
    }

    #[test]
    fn castling_by_dragging_the_king() {
        let mut h = Harness::from_fen("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        h.drag(Square::E1, Square::G1);
        assert_eq!(h.piece(Square::F1), Some(Role::Rook.of(Color::White)));
    }

    #[test]
    fn promotion_choice_and_cancel() {
        let mut h = Harness::from_fen("7k/8/8/8/8/8/p7/7K b - - 0 1");
        h.drag(Square::A2, Square::A1);
        assert!(h.view.promoting.is_some() && !h.game.can_undo());
        h.click(Square::H5);
        assert!(h.view.promoting.is_none() && !h.game.can_undo());

        h.click(Square::A2);
        h.click(Square::A1);
        // Dama en a1, caballo en a2, torre en a3, alfil en a4.
        h.click(Square::A3);
        assert_eq!(h.piece(Square::A1), Some(Role::Rook.of(Color::Black)));
    }
}
