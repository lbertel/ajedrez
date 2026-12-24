//! Finales básicos para practicar contra el motor.

use shakmaty::{CastlingMode, Chess, Color, Position, fen::Fen};

use crate::{game::Status, play::Ending};

/// Jugadas propias que hay que aguantar en un final de tablas.
pub const HOLD_MOVES: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Win,
    Draw,
}

impl Goal {
    pub fn key(self) -> &'static str {
        match self {
            Goal::Win => "endgame-goal-win",
            Goal::Draw => "endgame-goal-draw",
        }
    }

    pub fn is_met(self, ending: &Ending, human: Color) -> bool {
        match ending {
            Ending::Board(Status::Checkmate { winner }) => *winner == human,
            Ending::Resigned(loser) | Ending::Time(loser) => *loser != human,
            Ending::EngineFailed(_) => false,
            Ending::Board(_) | Ending::TimeDraw | Ending::Agreement => self == Goal::Draw,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Basic,
    Intermediate,
    Advanced,
}

impl Level {
    pub fn key(self) -> &'static str {
        match self {
            Level::Basic => "endgame-level-basic",
            Level::Intermediate => "endgame-level-intermediate",
            Level::Advanced => "endgame-level-advanced",
        }
    }
}

pub struct Endgame {
    /// Identifica el final en los ajustes y en las traducciones.
    pub id: &'static str,
    pub level: Level,
    pub goal: Goal,
    /// Mueve primero quien practica.
    fen: &'static str,
}

impl Endgame {
    pub fn position(&self) -> Chess {
        self.fen
            .parse::<Fen>()
            .ok()
            .and_then(|fen| fen.into_position(CastlingMode::Standard).ok())
            .expect("final incluido válido")
    }

    pub fn human(&self) -> Color {
        self.position().turn()
    }

    pub fn name_key(&self) -> String {
        format!("endgame-{}", self.id)
    }

    pub fn hint_key(&self) -> String {
        format!("endgame-{}-hint", self.id)
    }
}

const fn endgame(id: &'static str, level: Level, goal: Goal, fen: &'static str) -> Endgame {
    Endgame {
        id,
        level,
        goal,
        fen,
    }
}

/// De menor a mayor dificultad.
pub const ENDGAMES: [Endgame; 12] = {
    use Goal::{Draw, Win};
    use Level::{Advanced, Basic, Intermediate};
    [
        endgame("ladder", Basic, Win, "4k3/8/8/8/8/8/8/R3K2R w - - 0 1"),
        endgame("queen", Basic, Win, "4k3/8/8/8/8/8/8/3QK3 w - - 0 1"),
        endgame("rook", Basic, Win, "4k3/8/8/8/8/8/8/R3K3 w - - 0 1"),
        endgame("pawn-win", Basic, Win, "8/8/4k3/8/4K3/8/4P3/8 w - - 0 1"),
        endgame("pawn-draw", Basic, Draw, "8/4k3/8/4P3/4K3/8/8/8 b - - 0 1"),
        endgame(
            "wrong-bishop",
            Intermediate,
            Draw,
            "6k1/8/8/6KP/8/3B4/8/8 b - - 0 1",
        ),
        endgame(
            "queen-pawn",
            Intermediate,
            Win,
            "Q7/8/8/8/8/6K1/3pk3/8 w - - 0 1",
        ),
        endgame(
            "lucena",
            Intermediate,
            Win,
            "1K1k4/1P6/8/8/8/8/r7/2R5 w - - 0 1",
        ),
        endgame(
            "philidor",
            Intermediate,
            Draw,
            "4k3/7R/r7/3KP3/8/8/8/8 b - - 0 1",
        ),
        endgame(
            "triangulation",
            Advanced,
            Win,
            "2k5/8/p1P5/P2K4/8/8/8/8 w - - 0 1",
        ),
        endgame("bishops", Advanced, Win, "4k3/8/8/8/8/8/8/2B1KB2 w - - 0 1"),
        endgame(
            "bishop-knight",
            Advanced,
            Win,
            "4k3/8/8/8/8/8/8/2B1K1N1 w - - 0 1",
        ),
    ]
};

/// Final que se está practicando.
pub struct Practice {
    pub index: usize,
    pub hint: bool,
    /// Ya se ha tenido en cuenta el resultado.
    pub recorded: bool,
}

impl Practice {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            hint: false,
            recorded: false,
        }
    }

    pub fn endgame(&self) -> &'static Endgame {
        &ENDGAMES[self.index]
    }

    /// Siguiente final sin resolver, volviendo al principio si hace falta.
    pub fn next(&self, solved: &[String]) -> Option<usize> {
        (self.index + 1..ENDGAMES.len())
            .chain(0..self.index)
            .find(|&i| !solved.iter().any(|id| id == ENDGAMES[i].id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::I18n;

    #[test]
    fn every_endgame_is_playable_and_translated() {
        for language in ["es", "en"] {
            let i18n = I18n::from_system(Some(language));
            for endgame in &ENDGAMES {
                assert!(!endgame.position().is_game_over(), "{}", endgame.id);
                for key in [endgame.name_key(), endgame.hint_key()] {
                    assert_ne!(i18n.tr(&key), key, "{language}");
                }
            }
        }
    }

    #[test]
    fn goals() {
        let mate = |winner| Ending::Board(Status::Checkmate { winner });
        let stalemate = Ending::Board(Status::Stalemate);
        let (white, black) = (Color::White, Color::Black);
        assert!(Goal::Win.is_met(&mate(white), white));
        assert!(!Goal::Win.is_met(&stalemate, white));
        assert!(!Goal::Win.is_met(&Ending::Resigned(white), white));
        assert!(Goal::Draw.is_met(&stalemate, black));
        assert!(Goal::Draw.is_met(&Ending::Agreement, black));
        assert!(!Goal::Draw.is_met(&mate(white), black));
        assert!(!Goal::Draw.is_met(&Ending::EngineFailed(String::new()), black));
    }

    #[test]
    fn next_skips_solved_ones() {
        let last = Practice::new(ENDGAMES.len() - 1);
        assert_eq!(last.next(&[]), Some(0));
        assert_eq!(last.next(&["ladder".to_owned()]), Some(1));
        let all: Vec<_> = ENDGAMES.iter().map(|e| e.id.to_owned()).collect();
        assert_eq!(last.next(&all), None);
    }
}
