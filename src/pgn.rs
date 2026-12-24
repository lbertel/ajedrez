//! Lectura y escritura de partidas en PGN.

use std::{
    io::{self, Read},
    ops::ControlFlow,
};

use pgn_reader::{Nag, RawComment, RawTag, Reader, SanPlus, Skip, Visitor};
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, fen::Fen};

use crate::game::{Game, NodeId, ROOT, Status, Token};

/// Variantes anidadas que se leen; las más profundas se omiten.
const MAX_DEPTH: usize = 64;
const LINE_WIDTH: usize = 80;
/// Cabeceras obligatorias, en su orden, con el valor que indica que no se conocen.
const ROSTER: [(&str, &str); 6] = [
    ("Event", "?"),
    ("Site", "?"),
    ("Date", "????.??.??"),
    ("Round", "?"),
    ("White", "?"),
    ("Black", "?"),
];

#[derive(Debug)]
pub enum ReadError {
    Io(io::Error),
    NoGame,
    Position,
    Variant(String),
}

pub struct Loaded {
    pub game: Game,
    /// Primera jugada no válida; su línea se ha cargado hasta ahí.
    pub illegal: Option<String>,
}

/// Entrada de la lista de partidas de un archivo.
#[derive(Debug)]
pub struct Entry {
    /// Lugar en el archivo, para `read_game`.
    pub index: usize,
    pub label: String,
    pub has_tags: bool,
}

/// Lista las partidas leyendo solo las cabeceras.
pub fn list_games(reader: impl Read) -> io::Result<Vec<Entry>> {
    let mut reader = Reader::new(reader);
    let mut entries = Vec::new();
    for index in 0.. {
        match reader.read_game(&mut Lister) {
            Ok(Some(Some(tags))) => entries.push(Entry {
                index,
                label: tags.label(),
                has_tags: tags.any,
            }),
            Ok(Some(None)) => {}
            Ok(None) => break,
            // Se aprovechan las partidas anteriores al error.
            Err(_) if !entries.is_empty() => break,
            Err(err) => return Err(err),
        }
    }
    Ok(entries)
}

/// Lee la partida número `index`, contando desde 0.
pub fn read_game(reader: impl Read, index: usize) -> Result<Loaded, ReadError> {
    let mut reader = Reader::new(reader);
    for _ in 0..index {
        reader.skip_game().map_err(ReadError::Io)?;
    }
    reader
        .read_game(&mut Loader)
        .map_err(ReadError::Io)?
        .ok_or(ReadError::NoGame)?
}

#[derive(Default)]
struct ListTags {
    any: bool,
    white: String,
    black: String,
    result: String,
    date: String,
    event: String,
}

impl ListTags {
    fn label(&self) -> String {
        let or_unknown = |s: &str| if s.is_empty() { "?" } else { s }.to_owned();
        let mut label = format!("{} – {}", or_unknown(&self.white), or_unknown(&self.black));
        for detail in [&self.result, &self.date, &self.event] {
            if !detail.is_empty() && !detail.starts_with('?') {
                label.push_str(" · ");
                label.push_str(detail);
            }
        }
        label
    }
}

struct Lister;

impl Visitor for Lister {
    type Tags = ListTags;
    type Movetext = ListTags;
    /// `None` si no hay ni cabeceras ni jugadas.
    type Output = Option<ListTags>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(ListTags::default())
    }

    fn tag(
        &mut self,
        tags: &mut ListTags,
        name: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        tags.any = true;
        let field = match name {
            b"White" => &mut tags.white,
            b"Black" => &mut tags.black,
            b"Result" => &mut tags.result,
            b"Date" => &mut tags.date,
            b"Event" => &mut tags.event,
            _ => return ControlFlow::Continue(()),
        };
        *field = value.decode_utf8_lossy().into_owned();
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: ListTags) -> ControlFlow<Self::Output, ListTags> {
        ControlFlow::Continue(tags)
    }

    fn san(&mut self, tags: &mut ListTags, _san: SanPlus) -> ControlFlow<Self::Output> {
        ControlFlow::Break(Some(std::mem::take(tags)))
    }

    fn end_game(&mut self, tags: ListTags) -> Self::Output {
        tags.any.then_some(tags)
    }
}

struct Loader;

/// Línea que se está leyendo: la principal o una variante.
struct Level {
    node: NodeId,
    /// Aún no ha aparecido ninguna jugada.
    empty: bool,
    /// Ha aparecido una jugada no válida: se omite el resto de la línea.
    broken: bool,
}

struct Movetext {
    game: Game,
    illegal: Option<String>,
    line: Level,
    /// Líneas en las que está anidada la actual.
    outer: Vec<Level>,
    /// Comentario leído antes de la primera jugada de una variante.
    intro: String,
    /// Comienzo de un comentario que llega en varios trozos.
    partial: Vec<u8>,
}

impl Visitor for Loader {
    type Tags = Vec<(String, String)>;
    type Movetext = Movetext;
    type Output = Result<Loaded, ReadError>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(Vec::new())
    }

    fn tag(
        &mut self,
        tags: &mut Self::Tags,
        name: &[u8],
        value: RawTag<'_>,
    ) -> ControlFlow<Self::Output> {
        let name = String::from_utf8_lossy(name).into_owned();
        let value = value.decode_utf8_lossy().into_owned();
        // Si una cabecera se repite, vale la última.
        tags.retain(|(key, _)| *key != name);
        tags.push((name, value));
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, mut tags: Self::Tags) -> ControlFlow<Self::Output, Movetext> {
        let mut start = Chess::default();
        for (name, value) in &tags {
            let standard = ["", "standard", "chess", "from position"];
            if name == "Variant" && !standard.contains(&value.to_lowercase().as_str()) {
                return ControlFlow::Break(Err(ReadError::Variant(value.clone())));
            }
            if name == "FEN" {
                match parse_fen(value) {
                    Some(Ok(position)) => start = position,
                    _ => return ControlFlow::Break(Err(ReadError::Position)),
                }
            }
        }
        tags.retain(|(name, _)| name != "FEN" && name != "SetUp");
        let mut game = Game::from_position(start);
        game.headers = tags;
        ControlFlow::Continue(Movetext {
            game,
            illegal: None,
            line: Level {
                node: ROOT,
                empty: true,
                broken: false,
            },
            outer: Vec::new(),
            intro: String::new(),
            partial: Vec::new(),
        })
    }

    fn san(&mut self, text: &mut Movetext, san: SanPlus) -> ControlFlow<Self::Output> {
        if text.line.broken {
            return ControlFlow::Continue(());
        }
        let position = text.game.position_at(text.line.node);
        let node = san
            .san
            .to_move(position)
            .ok()
            .and_then(|mv| text.game.add_move(text.line.node, mv));
        if let Some(node) = node {
            text.line.node = node;
            text.line.empty = false;
            let intro = std::mem::take(&mut text.intro);
            append_comment(&mut text.game.node_mut(node).intro, &intro);
        } else {
            text.line.broken = true;
            text.illegal.get_or_insert_with(|| san.to_string());
        }
        ControlFlow::Continue(())
    }

    fn nag(&mut self, text: &mut Movetext, nag: Nag) -> ControlFlow<Self::Output> {
        if !text.line.broken && !text.line.empty {
            let nags = &mut text.game.node_mut(text.line.node).nags;
            if !nags.contains(&nag.0) {
                nags.push(nag.0);
            }
        }
        ControlFlow::Continue(())
    }

    fn partial_comment(
        &mut self,
        text: &mut Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        text.partial.extend_from_slice(comment.as_bytes());
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        text: &mut Movetext,
        comment: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        let mut bytes = std::mem::take(&mut text.partial);
        bytes.extend_from_slice(comment.as_bytes());
        let comment = String::from_utf8_lossy(&bytes);
        if text.line.broken {
            return ControlFlow::Continue(());
        }
        let target = if text.line.empty && !text.outer.is_empty() {
            &mut text.intro
        } else {
            &mut text.game.node_mut(text.line.node).comment
        };
        append_comment(target, &comment);
        ControlFlow::Continue(())
    }

    fn begin_variation(&mut self, text: &mut Movetext) -> ControlFlow<Self::Output, Skip> {
        // Una variante sustituye a la última jugada, así que parte de la posición anterior.
        let parent = text.game.parent(text.line.node);
        let skip = text.line.broken || text.line.empty || text.outer.len() >= MAX_DEPTH;
        let variation = Level {
            node: parent.unwrap_or(ROOT),
            empty: true,
            broken: skip,
        };
        text.outer
            .push(std::mem::replace(&mut text.line, variation));
        text.intro.clear();
        ControlFlow::Continue(Skip(skip))
    }

    fn end_variation(&mut self, text: &mut Movetext) -> ControlFlow<Self::Output> {
        // Puede haber paréntesis de cierre sin su apertura.
        if let Some(outer) = text.outer.pop() {
            text.line = outer;
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, text: Movetext) -> Self::Output {
        if !text.game.has_moves() && text.game.headers.is_empty() && text.illegal.is_none() {
            return Err(ReadError::NoGame);
        }
        Ok(Loaded {
            game: text.game,
            illegal: text.illegal,
        })
    }
}

/// `None` si el texto no es un FEN; `Some(Err)` si lo es pero la posición no es válida.
pub fn parse_fen(text: &str) -> Option<Result<Chess, ()>> {
    let fen: Fen = text.trim().parse().ok()?;
    Some(fen.into_position(CastlingMode::Standard).map_err(|_| ()))
}

fn append_comment(target: &mut String, comment: &str) {
    for word in comment.split_whitespace() {
        if !target.is_empty() {
            target.push(' ');
        }
        target.push_str(word);
    }
}

/// Resultado para el PGN: el de las cabeceras si lo hay, o el de la línea principal.
fn result(game: &Game) -> &str {
    if let Some(result @ ("1-0" | "0-1" | "1/2-1/2")) = game.header("Result") {
        return result;
    }
    match game.status_at(game.main_line_end()) {
        Status::ToMove { .. } => "*",
        Status::Checkmate {
            winner: Color::White,
        } => "1-0",
        Status::Checkmate {
            winner: Color::Black,
        } => "0-1",
        _ => "1/2-1/2",
    }
}

pub fn write_game(game: &Game) -> String {
    let mut out = String::new();
    let result = result(game);
    for (name, unknown) in ROSTER {
        push_tag(&mut out, name, game.header(name).unwrap_or(unknown));
    }
    push_tag(&mut out, "Result", result);
    for (name, value) in &game.headers {
        if name != "Result" && !ROSTER.iter().any(|(key, _)| key == name) {
            push_tag(&mut out, name, value);
        }
    }
    if *game.start() != Chess::default() {
        let fen = Fen::from_position(game.start(), EnPassantMode::Legal);
        push_tag(&mut out, "SetUp", "1");
        push_tag(&mut out, "FEN", &fen.to_string());
    }
    out.push('\n');

    let mut text = Wrapped::default();
    for token in game.tokens() {
        match token {
            Token::Move { node, numbered } => {
                game.move_text(node, numbered)
                    .split(' ')
                    .for_each(|word| text.word(word));
                for nag in &game.node(node).nags {
                    text.word(&format!("${nag}"));
                }
            }
            Token::Comment(comment) => {
                // El PGN no permite `}` dentro de un comentario.
                let comment = format!("{{{}}}", comment.replace('}', ")"));
                comment_words(&comment)
                    .iter()
                    .for_each(|word| text.word(word));
            }
            Token::OpenVariation => text.open(),
            Token::CloseVariation => text.close(),
        }
    }
    text.word(result);
    out.push_str(&text.out);
    out.push('\n');
    out
}

/// Palabras de un comentario. Las órdenes como `[%eval 0.3]` van enteras, porque otros
/// programas pueden no leerlas si se parten entre dos líneas.
fn comment_words(comment: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut in_command = false;
    for word in comment.split(' ') {
        match words.last_mut() {
            Some(last) if in_command => {
                last.push(' ');
                last.push_str(word);
            }
            _ => words.push(word.to_owned()),
        }
        in_command = (in_command || word.contains("[%")) && !word.contains(']');
    }
    words
}

fn push_tag(out: &mut String, name: &str, value: &str) {
    let value = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\n', '\r'], " ");
    out.push_str(&format!("[{name} \"{value}\"]\n"));
}

/// Texto partido en líneas de hasta `LINE_WIDTH` caracteres.
#[derive(Default)]
struct Wrapped {
    out: String,
    column: usize,
    /// Paréntesis que irán pegados a la palabra siguiente.
    prefix: String,
}

impl Wrapped {
    fn word(&mut self, word: &str) {
        let word = std::mem::take(&mut self.prefix) + word;
        let width = word.chars().count();
        // Un `%` a principio de línea la convertiría en una línea ignorada.
        if self.column > 0 {
            if self.column + 1 + width > LINE_WIDTH && !word.starts_with('%') {
                self.out.push('\n');
                self.column = 0;
            } else {
                self.out.push(' ');
                self.column += 1;
            }
        }
        self.out.push_str(&word);
        self.column += width;
    }

    fn open(&mut self) {
        self.prefix.push('(');
    }

    fn close(&mut self) {
        self.out.push(')');
        self.column += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"[Event "Prueba \"A\""]
[White "Ana"]
[Black "Beto"]
[Result "1-0"]
[ECO "C20"]

{Comienzo} 1. e4 $1 {Mejor así} (1. d4 d5 (1... Nf6 2. c4) 2. c4) ({Otra} 1. c4)
1... e5 2. Nf3 Nc6 1-0
"#;

    fn load(text: &str) -> Loaded {
        read_game(text.as_bytes(), 0).unwrap()
    }

    fn movetext(pgn: &str) -> &str {
        pgn.split_once("\n\n").unwrap().1.trim_end()
    }

    #[test]
    fn round_trip_with_variations_comments_and_nags() {
        let loaded = load(SAMPLE);
        assert!(loaded.illegal.is_none());
        let text = write_game(&loaded.game);
        assert_eq!(
            movetext(&text).replace('\n', " "),
            "{Comienzo} 1. e4 $1 {Mejor así} (1. d4 d5 (1... Nf6 2. c4) 2. c4) \
             ({Otra} 1. c4) 1... e5 2. Nf3 Nc6 1-0"
        );
        assert!(text.contains("[Event \"Prueba \\\"A\\\"\"]\n[Site \"?\"]"));
        assert!(text.contains("[Result \"1-0\"]\n[ECO \"C20\"]\n"));
        assert!(text.lines().all(|l| l.chars().count() <= LINE_WIDTH + 1));
        assert_eq!(write_game(&load(&text).game), text);
    }

    #[test]
    fn custom_start_position_round_trip() {
        let fen = "4k3/8/8/8/8/8/4P3/4K2R b K - 3 40";
        let game = load(&format!("[FEN \"{fen}\"]\n\n40... Kd8 41. O-O *")).game;
        let text = write_game(&game);
        assert!(text.contains(&format!("[SetUp \"1\"]\n[FEN \"{fen}\"]")));
        assert_eq!(movetext(&text), "40... Kd8 41. O-O *");
    }

    #[test]
    fn long_comments_are_not_split_into_pieces() {
        let word = "ñandú".repeat(400);
        let game = load(&format!("1. e4 {{{word} fin}} *")).game;
        assert_eq!(game.node(1).comment, format!("{word} fin"));
    }

    #[test]
    fn comment_commands_stay_on_one_line() {
        assert_eq!(
            comment_words("{[%eval 0.93] Bien [%clk 1:00]}"),
            ["{[%eval 0.93]", "Bien", "[%clk 1:00]}"]
        );
        // Sin cerrar no se pierde nada.
        assert_eq!(
            comment_words("{[%eval 0.93 a}").join(" "),
            "{[%eval 0.93 a}"
        );
    }

    #[test]
    fn illegal_move_keeps_what_came_before() {
        let loaded = load("1. e4 e5 (1... e4 2. d4) 2. Ke3 Nc6 {no} (2... d6) *");
        assert_eq!(loaded.illegal.as_deref(), Some("e4"));
        assert_eq!(movetext(&write_game(&loaded.game)), "1. e4 e5 *");
    }

    #[test]
    fn game_continues_after_threefold_repetition() {
        let game = load("1. Nf3 Nf6 2. Ng1 Ng8 3. Nf3 Nf6 4. Ng1 Ng8 5. e4 *").game;
        assert!(movetext(&write_game(&game)).ends_with("5. e4 *"));
    }

    #[test]
    fn result_comes_from_the_board_when_missing() {
        let game = load("1. f3 e5 2. g4 Qh4#").game;
        assert!(write_game(&game).contains("[Result \"0-1\"]"));
        assert!(write_game(&Game::new()).ends_with("[Result \"*\"]\n\n*\n"));
    }

    #[test]
    fn lists_and_reads_several_games() {
        let text = format!("\u{feff}{SAMPLE}\n[White \"Eva\"]\n[Date \"2026.01.02\"]\n\n1. d4 *\n");
        let entries = list_games(text.as_bytes()).unwrap();
        let labels: Vec<_> = entries.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Ana – Beto · 1-0 · Prueba \"A\"", "Eva – ? · 2026.01.02"]
        );
        let second = read_game(text.as_bytes(), entries[1].index).unwrap().game;
        assert_eq!(second.header("White"), Some("Eva"));
        assert!(movetext(&write_game(&second)).starts_with("1. d4"));
    }

    #[test]
    fn rejects_what_is_not_a_game() {
        assert!(list_games("hola, ¿qué tal?".as_bytes()).is_ok_and(|e| e.is_empty()));
        assert!(matches!(
            read_game("[FEN \"8/8/8/8/8/8/8/8 w - - 0 1\"]\n\n*".as_bytes(), 0),
            Err(ReadError::Position)
        ));
        assert!(matches!(
            read_game("[Variant \"Atomic\"]\n\n1. e4 *".as_bytes(), 0),
            Err(ReadError::Variant(_))
        ));
        assert!(parse_fen("1. e4 e5").is_none());
        assert!(parse_fen("8/8/8/8/8/8/8/8 w - - 0 1").is_some_and(|p| p.is_err()));
    }

    #[test]
    fn excessive_nesting_does_not_overflow() {
        let text = format!("1. e4 {} *", "(1. d4 ".repeat(100_000));
        assert!(load(&text).game.has_moves());
    }
}
