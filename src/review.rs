//! Revisión automática: analiza la línea principal entera, marca los errores y calcula la
//! precisión de cada jugador.

use std::path::Path;

use eframe::egui::{
    self, Color32, CursorIcon, Grid, Mesh, Painter, Pos2, ProgressBar, Rect, RichText, Sense,
    Shape, Stroke, Ui, pos2,
};
use shakmaty::{ByColor, Color, Position};

use crate::{
    engine::{Engine, Line, Phase, Score},
    game::{Game, NodeId, Status, destination},
    i18n::I18n,
    theme::{primary_button, secondary},
};

pub const MIN_DEPTH: u32 = 8;
pub const MAX_DEPTH: u32 = 24;
pub const MIN_TIME: u32 = 100;
pub const MAX_TIME: u32 = 5000;

/// Ventaja máxima, en centipeones, que distingue la gráfica: más es ganar igualmente.
const MAX_CP: i32 = 1000;
/// Medias jugadas de la mejor línea que se añaden a la partida como variante.
const VARIATION_PLIES: usize = 8;

const GRAPH_WHITE: Color32 = Color32::from_rgb(0xe8, 0xe8, 0xe8);
const GRAPH_BLACK: Color32 = Color32::from_rgb(0x48, 0x48, 0x48);
const GRAPH_LINE: Color32 = Color32::from_rgb(0x88, 0x88, 0x88);

/// Límite del motor en cada posición.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Depth(u32),
    /// Milisegundos.
    Time(u32),
}

impl Limit {
    fn go_command(self) -> String {
        match self {
            Limit::Depth(depth) => format!("go depth {depth}"),
            Limit::Time(ms) => format!("go movetime {ms}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Mark {
    const ALL: [Mark; 3] = [Mark::Inaccuracy, Mark::Mistake, Mark::Blunder];

    /// Según cuánto baja la probabilidad de ganar del que mueve, de 0 a 1.
    fn from_loss(loss: f32) -> Option<Self> {
        match loss {
            0.15.. => Some(Mark::Blunder),
            0.10.. => Some(Mark::Mistake),
            0.05.. => Some(Mark::Inaccuracy),
            _ => None,
        }
    }

    pub fn from_nag(nag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|mark| mark.nag() == nag)
    }

    fn nag(self) -> u8 {
        match self {
            Mark::Inaccuracy => 6,
            Mark::Mistake => 2,
            Mark::Blunder => 4,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Mark::Inaccuracy => "?!",
            Mark::Mistake => "?",
            Mark::Blunder => "??",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Mark::Inaccuracy => "review-inaccuracy",
            Mark::Mistake => "review-mistake",
            Mark::Blunder => "review-blunder",
        }
    }

    /// Color para texto, con contraste suficiente en cada tema.
    pub fn color(self, dark: bool) -> Color32 {
        match (self, dark) {
            (Mark::Inaccuracy, true) => Color32::from_rgb(0xf0, 0xc0, 0x40),
            (Mark::Mistake, true) => Color32::from_rgb(0xff, 0x98, 0x48),
            (Mark::Blunder, true) => Color32::from_rgb(0xff, 0x70, 0x70),
            (Mark::Inaccuracy, false) => Color32::from_rgb(0x85, 0x5c, 0x00),
            (Mark::Mistake, false) => Color32::from_rgb(0xb0, 0x4c, 0x00),
            (Mark::Blunder, false) => Color32::from_rgb(0xc0, 0x20, 0x20),
        }
    }
}

/// Evaluación de una posición.
struct Eval {
    score: Score,
    /// Lo mejor en esa posición; `None` si la partida acaba ahí.
    line: Option<Line>,
}

impl Eval {
    /// Probabilidad de ganar de las blancas, de 0 a 1.
    fn white_share(&self) -> f32 {
        match self.score {
            Score::Cp(cp) => Score::Cp(cp.clamp(-MAX_CP, MAX_CP)).white_share(),
            mate => mate.white_share(),
        }
    }
}

pub struct Review {
    /// `None` cuando ha terminado o ha fallado.
    engine: Option<Engine>,
    error: Option<Option<String>>,
    limit: Limit,
    /// Línea principal, con la posición inicial.
    nodes: Vec<NodeId>,
    /// Evaluaciones de las primeras posiciones de `nodes`.
    evals: Vec<Eval>,
    /// Marca de cada jugada de `nodes`, sin la posición inicial.
    marks: Vec<Option<Mark>>,
    accuracy: Option<ByColor<Option<f32>>>,
    annotated: bool,
}

pub enum ReviewResponse {
    None,
    /// Cancelar o cerrar.
    Close,
    Annotate,
    OpenSettings,
}

impl Review {
    pub fn start(game: &Game, limit: Limit, engine: &Path, ctx: &egui::Context) -> Self {
        let (engine, error) = match Engine::start(engine, ctx) {
            Ok(engine) => (Some(engine), None),
            Err(err) => (None, Some(Some(err.to_string()))),
        };
        Self {
            engine,
            error,
            limit,
            nodes: game.main_line(),
            evals: Vec::new(),
            marks: Vec::new(),
            accuracy: None,
            annotated: false,
        }
    }

    pub fn is_running(&self) -> bool {
        self.engine.is_some()
    }

    /// Avanza el análisis. Devuelve si hay algo nuevo que mostrar.
    pub fn update(&mut self, game: &Game) -> bool {
        let mut changed = false;
        while let Some(engine) = &mut self.engine {
            if engine.phase() == Phase::Exited {
                self.engine = None;
                self.error = Some(None);
                return true;
            }
            let Some(&node) = self.nodes.get(self.evals.len()) else {
                self.engine = None;
                self.accuracy = Some(self.compute_accuracy(game));
                return true;
            };
            let eval = if let Some(score) = final_score(game, node) {
                Eval { score, line: None }
            } else {
                let options = "setoption name MultiPV value 1".to_owned();
                let request = game.search_request(node, options, self.limit.go_command());
                engine.search(Some(request));
                if engine.take_best().is_none() {
                    break;
                }
                let line = engine.analysis().lines.into_iter().next();
                // Sin puntuación se supone que no ha cambiado nada.
                let score = match (&line, self.evals.last()) {
                    (Some(line), _) => line.score,
                    (None, Some(previous)) => previous.score,
                    (None, None) => Score::Cp(0),
                };
                Eval { score, line }
            };
            self.push(game, eval);
            changed = true;
        }
        changed
    }

    fn push(&mut self, game: &Game, eval: Eval) {
        if let Some(before) = self.evals.last() {
            let index = self.evals.len();
            let mover = game.position_at(self.nodes[index - 1]).turn();
            let played = game.move_at(self.nodes[index]);
            // La mejor jugada nunca es un error, aunque la puntuación varíe al avanzar.
            let is_best = before.line.as_ref().map(|line| line.best) == played;
            let loss = win_share(before, mover) - win_share(&eval, mover);
            self.marks.push(Mark::from_loss(loss).filter(|_| !is_best));
        }
        self.evals.push(eval);
    }

    fn index(&self, node: NodeId) -> Option<usize> {
        self.nodes.iter().position(|&id| id == node)
    }

    pub fn mark(&self, node: NodeId) -> Option<Mark> {
        let index = self.index(node)?.checked_sub(1)?;
        *self.marks.get(index)?
    }

    /// Evaluación y mejor jugada de una posición ya revisada, para el tablero.
    pub fn hint(
        &self,
        node: NodeId,
    ) -> Option<(f32, Option<(shakmaty::Square, shakmaty::Square)>)> {
        let eval = self.evals.get(self.index(node)?)?;
        let arrow = eval.line.as_ref().and_then(|line| {
            let from = line.best.from()?;
            Some((from, destination(line.best)))
        });
        Some((eval.score.white_share(), arrow))
    }

    /// Precisión de 0 a 100 con la fórmula de Lichess: media entre la ponderada por lo
    /// movida que está la partida y la armónica, que castiga más los errores.
    fn compute_accuracy(&self, game: &Game) -> ByColor<Option<f32>> {
        let shares: Vec<f32> = self
            .evals
            .iter()
            .map(|eval| eval.white_share() * 100.0)
            .collect();
        let moves = shares.len().saturating_sub(1);
        let window = (moves / 10).clamp(2, 8);
        ByColor::new_with(|color| {
            let (mut weighted, mut weights, mut inverse, mut count) = (0.0, 0.0, 0.0, 0.0);
            for i in 0..moves {
                if game.position_at(self.nodes[i]).turn() != color {
                    continue;
                }
                // Ventana que acaba en esta jugada; las primeras comparten la inicial.
                let end = (i + 2).max(window).min(shares.len());
                let weight = deviation(&shares[end.saturating_sub(window)..end]).clamp(0.5, 12.0);
                let loss = color.fold_wb(shares[i] - shares[i + 1], shares[i + 1] - shares[i]);
                let accuracy = move_accuracy(loss);
                weighted += accuracy * weight;
                weights += weight;
                inverse += 1.0 / accuracy.max(0.1);
                count += 1.0;
            }
            (count > 0.0).then(|| f32::midpoint(weighted / weights, count / inverse))
        })
    }

    /// Escribe en la partida las marcas, las evaluaciones y las mejores líneas.
    pub fn annotate(&mut self, game: &mut Game) {
        for (i, mark) in self.marks.iter().enumerate() {
            let (before, after) = (&self.evals[i], &self.evals[i + 1]);
            let node = game.node_mut(self.nodes[i + 1]);
            if after.line.is_some() {
                let score = after.score.short();
                let score = score.trim_start_matches('+');
                let comment = without_commands(&node.comment, "%eval");
                node.comment = format!("[%eval {score}] {comment}").trim_end().to_owned();
            }
            node.nags.retain(|&nag| Mark::from_nag(nag).is_none());
            if let (Some(mark), Some(line)) = (mark, &before.line) {
                node.nags.push(mark.nag());
                let mut parent = self.nodes[i];
                for &mv in line.pv.iter().take(VARIATION_PLIES) {
                    let Some(node) = game.add_move(parent, mv) else {
                        break;
                    };
                    parent = node;
                }
            }
        }
        game.touch();
        self.annotated = true;
    }

    // Interfaz

    pub fn show_panel(&self, ui: &mut Ui, game: &Game, i18n: &I18n) -> ReviewResponse {
        let mut response = ReviewResponse::None;
        if let Some(error) = &self.error {
            let text = match error {
                Some(err) => i18n.tr_with("engine-error", &[("error", err.as_str().into())]),
                None => i18n.tr("engine-exited"),
            };
            ui.colored_label(ui.visuals().error_fg_color, text);
            ui.horizontal(|ui| {
                if ui.button(i18n.tr("action-settings")).clicked() {
                    response = ReviewResponse::OpenSettings;
                }
                if ui.button(i18n.tr("action-close")).clicked() {
                    response = ReviewResponse::Close;
                }
            });
            return response;
        }
        if self.is_running() {
            let (done, total) = (self.evals.len(), self.nodes.len());
            let args = [("done", done.into()), ("total", total.into())];
            ui.label(i18n.tr_with("review-progress", &args));
            ui.add(ProgressBar::new(done as f32 / total as f32).desired_height(8.0));
            if ui.button(i18n.tr("action-cancel")).clicked() {
                response = ReviewResponse::Close;
            }
            return response;
        }

        self.show_summary(ui, game, i18n);
        self.show_current(ui, game, i18n);
        ui.horizontal_wrapped(|ui| {
            let key = if self.annotated {
                "review-annotated"
            } else {
                "action-annotate"
            };
            if ui
                .add_enabled(!self.annotated, primary_button(ui, i18n.tr(key)))
                .on_hover_text(i18n.tr("review-annotate-hint"))
                .clicked()
            {
                response = ReviewResponse::Annotate;
            }
            if ui.button(i18n.tr("action-close-review")).clicked() {
                response = ReviewResponse::Close;
            }
        });
        response
    }

    /// Tabla con la precisión y los errores de cada jugador.
    fn show_summary(&self, ui: &mut Ui, game: &Game, i18n: &I18n) {
        Grid::new("review")
            .num_columns(3)
            .spacing([20.0, 4.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new(i18n.tr("side-white")).strong());
                ui.label(RichText::new(i18n.tr("side-black")).strong());
                ui.end_row();
                ui.label(i18n.tr("review-accuracy"));
                for color in Color::ALL {
                    let accuracy = self.accuracy.as_ref().and_then(|a| *a.get(color));
                    let text = accuracy.map_or_else(|| "–".to_owned(), |a| format!("{a:.0} %"));
                    ui.label(RichText::new(text).strong());
                }
                ui.end_row();
                for mark in Mark::ALL {
                    let text = format!("{} {}", i18n.tr(mark.key()), mark.symbol());
                    ui.label(RichText::new(text).color(mark.color(ui.visuals().dark_mode)));
                    for color in Color::ALL {
                        ui.label(self.count(game, mark, color).to_string());
                    }
                    ui.end_row();
                }
            });
    }

    fn count(&self, game: &Game, mark: Mark, color: Color) -> usize {
        self.marks
            .iter()
            .zip(&self.nodes)
            .filter(|(found, before)| {
                **found == Some(mark) && game.position_at(**before).turn() == color
            })
            .count()
    }

    /// Comentario de la jugada que se está mirando: qué error es y qué había mejor.
    fn show_current(&self, ui: &mut Ui, game: &Game, i18n: &I18n) {
        let node = game.current();
        let (Some(mark), Some(index)) = (self.mark(node), self.index(node)) else {
            ui.label(secondary(ui, i18n.tr("review-hint")));
            return;
        };
        let (before, after) = (&self.evals[index - 1], &self.evals[index]);
        let text = format!(
            "{}{} · {} ({})",
            game.move_text(node, true),
            mark.symbol(),
            i18n.tr(mark.key()),
            after.score.short(),
        );
        ui.label(
            RichText::new(text)
                .color(mark.color(ui.visuals().dark_mode))
                .strong(),
        );
        if let Some(line) = &before.line {
            let args = [
                ("line", line.san.as_str().into()),
                ("score", before.score.short().into()),
            ];
            ui.label(i18n.tr_with("review-best", &args));
        }
    }

    /// Gráfica de la ventaja. Devuelve la posición en la que se ha hecho clic.
    pub fn show_graph(&self, ui: &mut Ui, game: &Game) -> Option<NodeId> {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let response = response.on_hover_cursor(CursorIcon::PointingHand);
        let last = self.nodes.len().saturating_sub(1).max(1);
        let x = |index: usize| rect.left() + rect.width() * index as f32 / last as f32;
        let points: Vec<Pos2> = self
            .evals
            .iter()
            .enumerate()
            .map(|(i, eval)| pos2(x(i), rect.bottom() - rect.height() * eval.white_share()))
            .collect();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, GRAPH_BLACK);
        painter.add(area_below(&points, rect.bottom()));
        painter.hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, GRAPH_LINE),
        );

        let accent = ui.visuals().selection.bg_fill;
        if let Some(index) = self.index(game.current()) {
            painter.vline(x(index), rect.y_range(), Stroke::new(2.0, accent));
        }
        for (mark, &point) in self.marks.iter().zip(points.iter().skip(1)) {
            if let Some(mark) = mark {
                paint_dot(&painter, point, mark.color(true));
            }
        }

        let index_at = |pos: Pos2| {
            let index = (pos.x - rect.left()) / rect.width() * last as f32;
            (index.round().max(0.0) as usize).min(self.evals.len().saturating_sub(1))
        };
        if self.evals.is_empty() {
            return None;
        }
        // También se puede arrastrar para recorrer la partida.
        let pressed = response.is_pointer_button_down_on() || response.clicked();
        let target = response
            .interact_pointer_pos()
            .filter(|_| pressed)
            .map(|pos| self.nodes[index_at(pos)]);
        if let Some(pos) = response.hover_pos() {
            let index = index_at(pos);
            painter.vline(x(index), rect.y_range(), Stroke::new(1.0, accent));
            let mark = index.checked_sub(1).and_then(|i| self.marks[i]);
            let text = format!(
                "{}{}  {}",
                game.move_text(self.nodes[index], true),
                mark.map_or("", Mark::symbol),
                self.evals[index].score.short()
            );
            response.on_hover_text_at_pointer(text.trim_start().to_owned());
        }
        target.filter(|&node| node != game.current())
    }
}

fn paint_dot(painter: &Painter, center: Pos2, color: Color32) {
    painter.circle(center, 4.0, color, Stroke::new(1.0, Color32::BLACK));
}

/// Relleno entre la curva y el borde inferior.
fn area_below(points: &[Pos2], bottom: f32) -> Shape {
    let mut mesh = Mesh::default();
    for (i, &point) in points.iter().enumerate() {
        mesh.colored_vertex(point, GRAPH_WHITE);
        mesh.colored_vertex(pos2(point.x, bottom), GRAPH_WHITE);
        if i > 0 {
            let v = 2 * i as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v, v + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Puntuación de una posición en la que ya no se puede jugar.
fn final_score(game: &Game, node: NodeId) -> Option<Score> {
    if !game.position_at(node).is_game_over() {
        // Una triple repetición no impide que la partida siga en el PGN.
        return None;
    }
    Some(match game.status_at(node) {
        Status::Checkmate { winner } => Score::Mate { winner, moves: 0 },
        _ => Score::Cp(0),
    })
}

fn win_share(eval: &Eval, color: Color) -> f32 {
    let white = eval.white_share();
    color.fold_wb(white, 1.0 - white)
}

/// Precisión de una jugada según los puntos de probabilidad de ganar que pierde.
fn move_accuracy(loss: f32) -> f32 {
    if loss <= 0.0 {
        return 100.0;
    }
    // El punto final compensa la imprecisión del propio análisis.
    (103.1668 * (-0.04354 * loss).exp() - 3.1669 + 1.0).clamp(0.0, 100.0)
}

fn deviation(values: &[f32]) -> f32 {
    let count = values.len() as f32;
    let mean = values.iter().sum::<f32>() / count;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count;
    variance.sqrt()
}

/// Quita de un comentario las órdenes como `[%eval 0.3]` cuyo nombre empiece por `name`.
/// Con `%` las quita todas.
pub fn without_commands(comment: &str, name: &str) -> String {
    let mut out = String::new();
    let mut rest = comment;
    while let Some(start) = rest.find('[') {
        let (before, tail) = rest.split_at(start);
        out.push_str(before);
        match tail.find(']') {
            Some(end) if tail[1..].starts_with(name) => rest = &tail[end + 1..],
            _ => {
                out.push('[');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Alto de la gráfica bajo el tablero, según el espacio que haya.
pub fn graph_height(area: Rect) -> f32 {
    (area.height() * 0.15).clamp(50.0, 110.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config, pgn};
    use std::time::{Duration, Instant};

    fn load(pgn: &str) -> Game {
        pgn::read_game(pgn.as_bytes(), 0).unwrap().game
    }

    fn line(game: &Game, node: NodeId, uci: &str, score: Score) -> Line {
        let position = game.position_at(node);
        let best = uci.parse::<shakmaty::uci::UciMove>().unwrap();
        let best = best.to_move(position).unwrap();
        Line {
            depth: 1,
            score,
            best,
            pv: vec![best],
            san: String::new(),
        }
    }

    /// Revisión sin motor, con la mejor jugada y la puntuación de cada posición.
    fn offline(game: &Game, evals: &[(&str, i32)]) -> Review {
        let mut review = Review {
            engine: None,
            error: None,
            limit: Limit::Depth(1),
            nodes: game.main_line(),
            evals: Vec::new(),
            marks: Vec::new(),
            accuracy: None,
            annotated: false,
        };
        for (i, &(uci, cp)) in evals.iter().enumerate() {
            let score = Score::Cp(cp);
            let line = Some(line(game, review.nodes[i], uci, score));
            review.push(game, Eval { score, line });
        }
        review.accuracy = Some(review.compute_accuracy(game));
        review
    }

    #[test]
    fn marks_depend_on_the_side_that_moves() {
        let game = load("1. e4 g5 2. a3 h6 *");
        // Negras empeoran mucho, blancas un poco menos, y la última es la mejor.
        let evals = [
            ("e2e4", 30),
            ("e7e5", 30),
            ("d2d4", 230),
            ("h7h6", 110),
            ("d2d4", 300),
        ];
        let review = offline(&game, &evals);
        assert_eq!(
            review.marks,
            [None, Some(Mark::Blunder), Some(Mark::Mistake), None]
        );
        assert_eq!(review.count(&game, Mark::Blunder, Color::Black), 1);
        assert_eq!(review.count(&game, Mark::Blunder, Color::White), 0);
        let accuracy = review.accuracy.unwrap();
        assert!(accuracy.white.unwrap() > accuracy.black.unwrap());
    }

    #[test]
    fn perfect_play_is_fully_accurate() {
        let game = load("1. e4 e5 2. Nf3 *");
        let evals = [("e2e4", 20), ("e7e5", 20), ("g1f3", 20), ("b8c6", 20)];
        let accuracy = offline(&game, &evals).accuracy.unwrap();
        assert!(accuracy.white.is_some_and(|a| a > 99.9));
        assert!(accuracy.black.is_some_and(|a| a > 99.9));
        // Quien no ha movido no tiene precisión.
        let game = load("1. e4 *");
        let accuracy = offline(&game, &evals[..2]).accuracy.unwrap();
        assert_eq!(accuracy.black, None);
    }

    #[test]
    fn huge_advantages_are_all_the_same() {
        let game = load("1. e4 e5 *");
        let review = offline(&game, &[("d2d4", 2500), ("d7d5", 1200), ("d2d4", 1900)]);
        assert_eq!(review.marks, [None, None]);
    }

    #[test]
    fn annotations_go_into_the_pgn_once() {
        let mut game = load("1. e4 $1 {Bien [%clk 0:01:00]} 1... g5 $4 *");
        let evals = [("e2e4", 30), ("e7e5", 30), ("d2d4", 230)];
        let mut review = offline(&game, &evals);
        let expected = "1. e4 $1 {[%eval 0.30] Bien [%clk 0:01:00]} \
             1... g5 $4 {[%eval 2.30]} (1... e5) *";
        for _ in 0..2 {
            review.annotate(&mut game);
            let text = pgn::write_game(&game);
            let (_, moves) = text.split_once("\n\n").unwrap();
            assert_eq!(moves.trim_end().replace('\n', " "), expected);
        }
    }

    #[test]
    fn comment_commands() {
        let text = "[%eval 0.3] Bien [x] [%clk 1:00]";
        assert_eq!(without_commands(text, "%eval"), "Bien [x] [%clk 1:00]");
        assert_eq!(without_commands(text, "%"), "Bien [x]");
        assert_eq!(without_commands("abierto [%eval", "%"), "abierto [%eval");
    }

    /// Con el motor real; se omite si no está instalado.
    #[test]
    fn real_engine_reviews_a_short_game() {
        let path = Path::new(config::DEFAULT_ENGINE);
        if !path.exists() {
            eprintln!("omitida: no existe {}", path.display());
            return;
        }
        let game = load("1. f3 e5 2. g4 Qh4# 0-1");
        let ctx = egui::Context::default();
        let mut review = Review::start(&game, Limit::Depth(10), path, &ctx);
        let start = Instant::now();
        while review.is_running() {
            review.update(&game);
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(review.error.is_none());
        assert_eq!(review.evals.len(), 5);
        assert_eq!(review.marks[2], Some(Mark::Blunder));
        assert_eq!(review.marks[3], None);
        assert_eq!(review.evals[4].white_share(), 0.0);
    }
}
