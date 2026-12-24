//! Partida en curso: posiciones, jugadas, deshacer y rehacer.

use shakmaty::{
    CastlingMode, CastlingSide, Chess, Color, EnPassantMode, Move, Position, Role, Square,
    fen::Fen, san::SanPlus,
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

pub type NodeId = usize;

/// Nodo de la posición inicial.
pub const ROOT: NodeId = 0;

/// Posición del árbol y la jugada que lleva a ella.
pub struct Node {
    parent: Option<NodeId>,
    mv: Option<(Move, SanPlus)>,
    after: Chess,
    /// La primera es la continuación principal; las demás, variantes.
    children: Vec<NodeId>,
    /// Hija por la que se pasó por última vez, para rehacer dentro de una variante.
    visited: Option<NodeId>,
    /// Comentario anterior a la jugada, al empezar una variante.
    pub intro: String,
    /// Comentario posterior a la jugada; en la raíz, el de la partida.
    pub comment: String,
    /// Anotaciones numéricas del PGN (`$1` es `!`).
    pub nags: Vec<u8>,
}

impl Node {
    fn new(parent: Option<NodeId>, mv: Option<(Move, SanPlus)>, after: Chess) -> Self {
        Self {
            parent,
            mv,
            after,
            children: Vec::new(),
            visited: None,
            intro: String::new(),
            comment: String::new(),
            nags: Vec::new(),
        }
    }
}

/// Elemento de la partida en el orden en que se escribe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Token<'a> {
    /// Jugada; con `numbered` lleva delante su número aunque sea de las negras.
    Move {
        node: NodeId,
        numbered: bool,
    },
    Comment(&'a str),
    OpenVariation,
    CloseVariation,
}

/// Partida como árbol de jugadas. Los nodos se guardan seguidos; al
/// quitar uno se desconecta de su padre, sin mover los demás.
pub struct Game {
    nodes: Vec<Node>,
    current: NodeId,
    status: Status,
    /// Cambia cada vez que se modifica la partida, para saber si está guardada.
    revision: u64,
    /// Cabeceras del PGN, sin `FEN` ni `SetUp`, que salen de la posición inicial.
    pub headers: Vec<(String, String)>,
}

impl Game {
    pub fn new() -> Self {
        Self::from_position(Chess::default())
    }

    pub fn from_position(start: Chess) -> Self {
        let mut game = Self {
            nodes: vec![Node::new(None, None, start)],
            current: ROOT,
            status: Status::Stalemate,
            revision: 0,
            headers: Vec::new(),
        };
        game.status = game.status_at(ROOT);
        game
    }

    pub fn start(&self) -> &Chess {
        &self.nodes[ROOT].after
    }

    pub fn position(&self) -> &Chess {
        &self.nodes[self.current].after
    }

    pub fn current(&self) -> NodeId {
        self.current
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id]
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.nodes[id].parent
    }

    pub fn position_at(&self, id: NodeId) -> &Chess {
        &self.nodes[id].after
    }

    pub fn has_moves(&self) -> bool {
        !self.nodes[ROOT].children.is_empty()
    }

    /// Piezas que ha capturado `color` hasta la posición actual, de menor a mayor valor.
    pub fn captured_by(&self, color: Color) -> Vec<Role> {
        let path = std::iter::successors(Some(self.current), |&id| self.nodes[id].parent);
        let mut roles: Vec<Role> = path
            // Tras la jugada le toca al otro bando.
            .filter(|&id| self.nodes[id].after.turn() != color)
            .filter_map(|id| self.move_at(id)?.capture())
            .collect();
        roles.sort_unstable();
        roles
    }

    pub fn last_move(&self) -> Option<Move> {
        self.move_at(self.current)
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let header = self.headers.iter().find(|(key, _)| key == name);
        header.map(|(_, value)| value.as_str())
    }

    pub fn set_header(&mut self, name: &str, value: &str) {
        self.revision += 1;
        match self.headers.iter_mut().find(|(key, _)| key == name) {
            Some(header) => value.clone_into(&mut header.1),
            None => self.headers.push((name.to_owned(), value.to_owned())),
        }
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

    /// Juega `mv` en la posición actual. Si ya estaba en el árbol la sigue; si no, crea una
    /// variante. Devuelve `false` si no es legal o la partida ha terminado.
    pub fn play(&mut self, mv: Move) -> bool {
        if self.status.is_over() {
            return false;
        }
        let Some(node) = self.add_move(self.current, mv) else {
            return false;
        };
        self.go_to(node);
        true
    }

    /// Añade `mv` detrás de `parent` sin moverse por la partida. No mira si hay tablas,
    /// porque las partidas de un PGN pueden seguir después de una triple repetición.
    pub fn add_move(&mut self, parent: NodeId, mv: Move) -> Option<NodeId> {
        let known = self.nodes[parent]
            .children
            .iter()
            .find(|&&child| self.nodes[child].mv.is_some_and(|(m, _)| m == mv));
        if let Some(&child) = known {
            return Some(child);
        }
        let mut after = self.nodes[parent].after.clone();
        if !after.is_legal(mv) {
            return None;
        }
        let san = SanPlus::from_move_and_play_unchecked(&mut after, mv);
        let id = self.nodes.len();
        self.nodes
            .push(Node::new(Some(parent), Some((mv, san)), after));
        self.nodes[parent].children.push(id);
        self.revision += 1;
        Some(id)
    }

    /// Quita `node` y todo lo que sigue. Si la posición actual estaba ahí, vuelve a la anterior.
    pub fn remove(&mut self, node: NodeId) {
        let Some(parent) = self.nodes[node].parent else {
            return;
        };
        if self.line_to(self.current).any(|id| id == node) {
            self.go_to(parent);
        }
        let parent = &mut self.nodes[parent];
        parent.children.retain(|&child| child != node);
        parent.visited = parent.visited.filter(|&child| child != node);
        self.revision += 1;
    }

    /// FEN de la posición actual.
    pub fn fen(&self) -> String {
        Fen::from_position(self.position(), EnPassantMode::Legal).to_string()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Petición de análisis de la posición actual; `None` si la partida ha terminado.
    pub fn analysis_request(&self, lines: usize) -> Option<Request> {
        if self.status.is_over() {
            return None;
        }
        let options = format!("setoption name MultiPV value {lines}");
        Some(self.search_request(self.current, options, "go infinite".to_owned()))
    }

    pub fn search_request(&self, node: NodeId, options: String, go: String) -> Request {
        let fen = Fen::from_position(self.start(), EnPassantMode::Legal);
        let mut command = format!("position fen {fen} moves");
        let mut path: Vec<Move> = self
            .line_to(node)
            .filter_map(|id| self.nodes[id].mv.map(|(mv, _)| mv))
            .collect();
        path.reverse();
        for mv in path {
            command.push(' ');
            mv.to_uci(CastlingMode::Standard)
                .append_to_string(&mut command);
        }
        Request {
            position: self.position_at(node).clone(),
            command,
            options,
            go,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.current != ROOT
    }

    pub fn can_redo(&self) -> bool {
        self.next().is_some()
    }

    pub fn undo(&mut self) {
        if let Some(parent) = self.parent(self.current) {
            self.go_to(parent);
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.next() {
            self.go_to(next);
        }
    }

    /// Avanza hasta el final de la línea en la que se está.
    pub fn go_to_end(&mut self) {
        while let Some(next) = self.next() {
            self.current = next;
        }
        self.go_to(self.current);
    }

    pub fn go_to(&mut self, node: NodeId) {
        self.current = node;
        self.status = self.status_at(node);
        let mut child = node;
        while let Some(parent) = self.nodes[child].parent {
            self.nodes[parent].visited = Some(child);
            child = parent;
        }
    }

    fn next(&self) -> Option<NodeId> {
        let node = &self.nodes[self.current];
        node.visited.or(node.children.first().copied())
    }

    /// `node` y sus antecesores, hasta la raíz.
    fn line_to(&self, node: NodeId) -> impl Iterator<Item = NodeId> {
        std::iter::successors(Some(node), |&id| self.nodes[id].parent)
    }

    /// Línea principal, desde la posición inicial.
    pub fn main_line(&self) -> Vec<NodeId> {
        std::iter::successors(Some(ROOT), |&id| self.nodes[id].children.first().copied()).collect()
    }

    /// Última posición de la línea principal.
    pub fn main_line_end(&self) -> NodeId {
        self.main_line().last().copied().unwrap_or(ROOT)
    }

    /// Jugada que lleva a `node`.
    pub fn move_at(&self, node: NodeId) -> Option<Move> {
        self.nodes[node].mv.map(|(mv, _)| mv)
    }

    /// Indica que se ha cambiado algo a través de `node_mut`.
    pub fn touch(&mut self) {
        self.revision += 1;
    }

    pub fn status_at(&self, node: NodeId) -> Status {
        let pos = &self.nodes[node].after;
        // El mate tiene prioridad sobre la regla de los 50 movimientos.
        if pos.is_checkmate() {
            Status::Checkmate {
                winner: !pos.turn(),
            }
        } else if pos.is_stalemate() {
            Status::Stalemate
        } else if pos.is_insufficient_material() {
            Status::InsufficientMaterial
        } else if self.repetitions(node) >= 3 {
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

    /// Veces que ha aparecido la posición en su línea, contando esta.
    /// La igualdad de `Chess` es la de la regla: piezas, turno, enroques y al paso legal.
    fn repetitions(&self, node: NodeId) -> usize {
        let pos = &self.nodes[node].after;
        self.line_to(node)
            .filter(|&id| self.nodes[id].after == *pos)
            .count()
    }

    /// Texto de la jugada, como `12. Nf3`, `12... Nc6` o `Nc6`.
    pub fn move_text(&self, id: NodeId, numbered: bool) -> String {
        let node = &self.nodes[id];
        let (Some(parent), Some((_, san))) = (node.parent, node.mv) else {
            return String::new();
        };
        let before = &self.nodes[parent].after;
        match (before.turn(), numbered) {
            (Color::White, _) => format!("{}. {san}", before.fullmoves()),
            (Color::Black, true) => format!("{}... {san}", before.fullmoves()),
            (Color::Black, false) => san.to_string(),
        }
    }

    /// La partida entera, con variantes y comentarios, en el orden del PGN.
    pub fn tokens(&self) -> Vec<Token<'_>> {
        let mut tokens = Vec::with_capacity(self.nodes.len());
        push_comment(&mut tokens, &self.nodes[ROOT].comment);
        self.push_line(&mut tokens, ROOT, true);
        tokens
    }

    /// Añade lo que sigue a `node`. La recursión es por variante, no por jugada.
    fn push_line<'a>(&'a self, tokens: &mut Vec<Token<'a>>, node: NodeId, numbered: bool) {
        let (mut node, mut numbered) = (node, numbered);
        while let Some((&main, variations)) = self.nodes[node].children.split_first() {
            numbered = self.push_move(tokens, main, numbered);
            for &variation in variations {
                tokens.push(Token::OpenVariation);
                let numbered_next = self.push_move(tokens, variation, true);
                self.push_line(tokens, variation, numbered_next);
                tokens.push(Token::CloseVariation);
                numbered = true;
            }
            node = main;
        }
    }

    /// Devuelve si la jugada siguiente tiene que repetir el número.
    fn push_move<'a>(&'a self, tokens: &mut Vec<Token<'a>>, id: NodeId, numbered: bool) -> bool {
        let node = &self.nodes[id];
        let intro = push_comment(tokens, &node.intro);
        tokens.push(Token::Move {
            node: id,
            numbered: numbered || intro,
        });
        push_comment(tokens, &node.comment)
    }
}

fn push_comment<'a>(tokens: &mut Vec<Token<'a>>, comment: &'a str) -> bool {
    if !comment.is_empty() {
        tokens.push(Token::Comment(comment));
    }
    !comment.is_empty()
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
    fn variations_keep_the_original_line() {
        let mut game = Game::new();
        play(&mut game, "e4 e5 Nf3 Nc6");
        game.undo();
        game.undo();
        play(&mut game, "Nc3 Nf6");
        // Rehacer vuelve a la variante visitada; la línea principal sigue ahí.
        game.undo();
        game.undo();
        game.redo();
        assert_eq!(game.last_move().unwrap().to(), Square::C3);
        game.undo();
        play(&mut game, "Nf3");
        assert!(game.can_redo());
        game.go_to_end();
        assert_eq!(game.last_move().unwrap().to(), Square::C6);
        assert_eq!(game.current(), game.main_line_end());

        let text: Vec<_> = game
            .tokens()
            .into_iter()
            .map(|token| match token {
                Token::Move { node, numbered } => game.move_text(node, numbered),
                Token::OpenVariation => "(".to_owned(),
                Token::CloseVariation => ")".to_owned(),
                Token::Comment(text) => text.to_owned(),
            })
            .collect();
        assert_eq!(text.join(" "), "1. e4 e5 2. Nf3 ( 2. Nc3 Nf6 ) 2... Nc6");
    }

    #[test]
    fn repetition_only_counts_its_own_line() {
        let mut game = Game::new();
        play(&mut game, "Nf3 Nf6 Ng1 Ng8");
        for _ in 0..2 {
            game.undo();
        }
        play(&mut game, "Nd4 Ng8 Nf3 Nf6");
        assert!(!game.status().is_over());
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

    #[test]
    fn captured_pieces_follow_the_current_position() {
        // Una captura normal, una al paso y otra en una variante.
        let pgn = "1. e4 d5 2. exd5 (2. Nc3 dxe4) 2... Qxd5 3. a4 h6 4. a5 b5 5. axb6 *";
        let mut game = crate::pgn::read_game(pgn.as_bytes(), 0).unwrap().game;
        game.go_to(ROOT);
        assert!(game.captured_by(Color::White).is_empty());
        game.go_to_end();
        assert_eq!(game.captured_by(Color::White), [Role::Pawn, Role::Pawn]);
        assert_eq!(game.captured_by(Color::Black), [Role::Pawn]);
        game.undo();
        assert_eq!(game.captured_by(Color::White), [Role::Pawn]);
    }
}
