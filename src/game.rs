//! Partida en curso: posiciones, jugadas, deshacer y rehacer.

use shakmaty::{
    CastlingMode, CastlingSide, Chess, Color, EnPassantMode, Move, Position, Square, fen::Fen,
};

use crate::engine::Request;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    ToMove { turn: Color, check: bool },
    Checkmate { winner: Color },
    Stalemate,
    InsufficientMaterial,
    ThreefoldRepetition,
    FiftyMoves,
}

impl Status {
    pub fn is_over(self) -> bool {
        !matches!(self, Status::ToMove { .. })
    }
}

struct Ply {
    mv: Move,
    after: Chess,
}

pub struct Game {
    start: Chess,
    plies: Vec<Ply>,
    /// Número de jugadas aplicadas; las siguientes se pueden rehacer.
    current: usize,
    status: Status,
}

impl Game {
    pub fn new() -> Self {
        Self::from_position(Chess::default())
    }

    pub fn from_position(start: Chess) -> Self {
        let mut game = Self {
            start,
            plies: Vec::new(),
            current: 0,
            status: Status::Stalemate,
        };
        game.status = game.compute_status();
        game
    }

    pub fn position(&self) -> &Chess {
        match self.current {
            0 => &self.start,
            n => &self.plies[n - 1].after,
        }
    }

    pub fn last_move(&self) -> Option<Move> {
        self.current.checked_sub(1).map(|i| self.plies[i].mv)
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Jugadas legales de la pieza situada en `from`; ninguna si la partida ha terminado.
    pub fn moves_from(&self, from: Square) -> Vec<Move> {
        if self.status.is_over() {
            return Vec::new();
        }
        let mut moves: Vec<Move> = self.position().legal_moves().into_iter().collect();
        moves.retain(|m| m.from() == Some(from));
        moves
    }

    /// Juega `mv` y descarta lo que hubiera para rehacer. Devuelve `false` si no es legal.
    pub fn play(&mut self, mv: Move) -> bool {
        if self.status.is_over() {
            return false;
        }
        let Ok(after) = self.position().clone().play(mv) else {
            return false;
        };
        self.plies.truncate(self.current);
        self.plies.push(Ply { mv, after });
        self.go_to(self.current + 1);
        true
    }

    /// Petición de análisis de la posición actual; `None` si la partida ha terminado.
    pub fn analysis_request(&self, lines: usize) -> Option<Request> {
        if self.status.is_over() {
            return None;
        }
        let fen = Fen::from_position(&self.start, EnPassantMode::Legal);
        let mut command = format!("position fen {fen} moves");
        for ply in &self.plies[..self.current] {
            command.push(' ');
            ply.mv
                .to_uci(CastlingMode::Standard)
                .append_to_string(&mut command);
        }
        Some(Request {
            position: self.position().clone(),
            command,
            lines,
        })
    }

    pub fn can_undo(&self) -> bool {
        self.current > 0
    }

    pub fn can_redo(&self) -> bool {
        self.current < self.plies.len()
    }

    pub fn undo(&mut self) {
        if self.can_undo() {
            self.go_to(self.current - 1);
        }
    }

    pub fn redo(&mut self) {
        if self.can_redo() {
            self.go_to(self.current + 1);
        }
    }

    fn go_to(&mut self, ply: usize) {
        self.current = ply;
        self.status = self.compute_status();
    }

    fn compute_status(&self) -> Status {
        let pos = self.position();
        // El mate tiene prioridad sobre la regla de los 50 movimientos.
        if pos.is_checkmate() {
            Status::Checkmate {
                winner: !pos.turn(),
            }
        } else if pos.is_stalemate() {
            Status::Stalemate
        } else if pos.is_insufficient_material() {
            Status::InsufficientMaterial
        } else if self.repetitions() >= 3 {
            Status::ThreefoldRepetition
        } else if pos.halfmoves() >= 100 {
            Status::FiftyMoves
        } else {
            Status::ToMove {
                turn: pos.turn(),
                check: pos.is_check(),
            }
        }
    }

    /// Veces que ha aparecido la posición actual, contando esta.
    /// La igualdad de `Chess` es la de la regla: piezas, turno, enroques y al paso legal.
    fn repetitions(&self) -> usize {
        let pos = self.position();
        std::iter::once(&self.start)
            .chain(self.plies[..self.current].iter().map(|p| &p.after))
            .filter(|p| *p == pos)
            .count()
    }
}

/// Casilla a la que va la pieza que se mueve. En el enroque, la del rey
/// (`Move::to` devuelve la de la torre).
pub fn destination(mv: Move) -> Square {
    match mv {
        Move::Castle { king, rook } => {
            let side = if rook > king {
                CastlingSide::KingSide
            } else {
                CastlingSide::QueenSide
            };
            Square::from_coords(side.king_to_file(), king.rank())
        }
        _ => mv.to(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{Role, san::San};

    fn from_fen(fen: &str) -> Game {
        let fen: Fen = fen.parse().unwrap();
        Game::from_position(fen.into_position(CastlingMode::Standard).unwrap())
    }

    fn play(game: &mut Game, sans: &str) {
        for san in sans.split_whitespace() {
            let mv = san
                .parse::<San>()
                .unwrap()
                .to_move(game.position())
                .unwrap();
            assert!(game.play(mv), "{san}");
        }
    }

    #[test]
    fn undo_and_redo() {
        let mut game = Game::new();
        play(&mut game, "e4 e5 Nf3");
        let end = game.position().clone();
        game.undo();
        game.undo();
        assert_eq!(game.position().turn(), Color::Black);
        assert_eq!(game.last_move().unwrap().to(), Square::E4);
        game.redo();
        game.redo();
        assert_eq!(game.position(), &end);
        assert!(!game.can_redo());

        game.undo();
        play(&mut game, "Nc3");
        assert!(!game.can_redo());
        for _ in 0..5 {
            game.undo();
        }
        assert_eq!(game.position(), &Chess::default());
        assert_eq!(game.last_move(), None);
    }

    #[test]
    fn checkmate_ends_game_and_can_be_undone() {
        let mut game = Game::new();
        play(&mut game, "f3 e5 g4 Qh4");
        assert_eq!(
            game.status(),
            Status::Checkmate {
                winner: Color::Black
            }
        );
        game.undo();
        assert!(!game.status().is_over());
        assert!(!game.moves_from(Square::D8).is_empty());
    }

    #[test]
    fn stalemate_and_insufficient_material() {
        let mut game = from_fen("7k/8/5KQ1/8/8/8/8/8 w - - 0 1");
        play(&mut game, "Qf7");
        assert_eq!(game.status(), Status::Stalemate);

        let mut game = from_fen("7k/8/8/8/8/8/1p6/K7 w - - 0 1");
        play(&mut game, "Kxb2");
        assert_eq!(game.status(), Status::InsufficientMaterial);
        assert!(game.moves_from(Square::H8).is_empty());
    }

    #[test]
    fn threefold_repetition() {
        let mut game = Game::new();
        play(&mut game, "Nf3 Nf6 Ng1 Ng8 Nf3 Nf6 Ng1");
        assert!(!game.status().is_over());
        play(&mut game, "Ng8");
        assert_eq!(game.status(), Status::ThreefoldRepetition);
        game.undo();
        assert!(!game.status().is_over());
    }

    #[test]
    fn repetition_requires_same_castling_rights() {
        let mut game = from_fen("4k3/8/8/8/8/8/4P3/4K2R w K - 0 1");
        // Al volver el rey a e1 ya no hay enroque: la posición inicial no cuenta.
        play(&mut game, "Kf1 Kd8 Ke1 Ke8 Kf1 Kd8 Ke1 Ke8");
        assert!(!game.status().is_over());
    }

    #[test]
    fn fifty_moves_but_mate_wins() {
        let mut game = from_fen("7k/8/8/8/8/8/4K3/R7 w - - 99 80");
        play(&mut game, "Kd3");
        assert_eq!(game.status(), Status::FiftyMoves);

        let mut game = from_fen("7k/8/6K1/8/8/8/8/R7 w - - 99 80");
        play(&mut game, "Ra8");
        assert_eq!(
            game.status(),
            Status::Checkmate {
                winner: Color::White
            }
        );
    }

    #[test]
    fn analysis_request_follows_the_current_move() {
        let mut game = from_fen("4k3/8/8/8/8/8/8/4K2R w K - 0 1");
        play(&mut game, "O-O Ke7");
        game.undo();
        assert_eq!(
            game.analysis_request(1).unwrap().command,
            "position fen 4k3/8/8/8/8/8/8/4K2R w K - 0 1 moves e1g1"
        );
        let mut game = Game::new();
        play(&mut game, "f3 e5 g4 Qh4");
        assert!(game.analysis_request(1).is_none());
    }

    #[test]
    fn castling_destination_is_the_king_square() {
        let game = from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let to: Vec<_> = game
            .moves_from(Square::E1)
            .into_iter()
            .filter(|m| m.is_castle())
            .map(destination)
            .collect();
        assert_eq!(to.len(), 2);
        assert!(to.contains(&Square::G1) && to.contains(&Square::C1));
    }

    #[test]
    fn en_passant_and_promotion() {
        let mut game = Game::new();
        play(&mut game, "e4 a6 e5 d5 exd6");
        assert_eq!(game.position().board().piece_at(Square::D5), None);

        let game = from_fen("7k/P7/8/8/8/8/8/K7 w - - 0 1");
        let roles: Vec<_> = game
            .moves_from(Square::A7)
            .iter()
            .filter_map(|m| m.promotion())
            .collect();
        assert_eq!(roles.len(), 4);
        assert!(roles.contains(&Role::Knight));
    }
}
