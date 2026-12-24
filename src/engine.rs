//! Motor UCI como proceso aparte.
//!
//! Un hilo lee la salida del motor y deja el último análisis en un estado compartido de
//! tamaño fijo. Las órdenes se dan desde la interfaz, que llama a `search` en cada cuadro.

use std::{
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use eframe::egui;
use shakmaty::{Chess, Color, Move, Position, san::SanPlus, uci::UciMove};

/// Medias jugadas que se muestran de cada línea.
const MAX_PLIES: usize = 14;
/// Tiempo mínimo entre repintados por información nueva del motor.
const REPAINT_INTERVAL: Duration = Duration::from_millis(100);

/// Evaluación desde el punto de vista de las blancas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    /// Centipeones.
    Cp(i32),
    /// Mate en N jugadas del bando `winner`.
    Mate { winner: Color, moves: u32 },
}

impl Score {
    /// Parte de la barra de ventaja que corresponde a las blancas, de 0 a 1.
    pub fn white_share(self) -> f32 {
        match self {
            Score::Cp(cp) => 1.0 / (1.0 + (-0.003_682 * cp as f32).exp()),
            Score::Mate { winner, .. } => f32::from(u8::from(winner.is_white())),
        }
    }

    /// Forma corta e independiente del idioma: `+0.35`, `#3`, `#-3`.
    pub fn short(self) -> String {
        match self {
            Score::Cp(0) => "0.00".to_owned(),
            Score::Cp(cp) => format!("{:+.2}", f64::from(cp) / 100.0),
            Score::Mate { winner, moves } => {
                format!("#{}{moves}", if winner.is_white() { "" } else { "-" })
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub depth: u32,
    pub score: Score,
    pub best: Move,
    /// Continuación, que empieza por `best`.
    pub pv: Vec<Move>,
    /// La misma en SAN con números de jugada.
    pub san: String,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    /// De mejor a peor.
    pub lines: Vec<Line>,
    pub nps: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Idle,
    Searching,
    Exited,
}

struct Shared {
    phase: Phase,
    /// Posición que se está buscando, para interpretar las jugadas del motor.
    position: Chess,
    /// Falso desde que se pide parar: lo que llegue ya es de una posición anterior.
    accept: bool,
    analysis: Analysis,
    /// Jugada elegida al terminar la búsqueda, y cuándo llegó.
    best: Option<(Move, Instant)>,
    /// Nombre que da el propio motor.
    name: Option<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub position: Chess,
    /// Orden `position` completa, con las jugadas previas para detectar repeticiones.
    pub command: String,
    /// Órdenes `setoption`, una por línea.
    pub options: String,
    /// Orden `go` con sus límites.
    pub go: String,
}

pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    shared: Arc<Mutex<Shared>>,
    /// Lo que está buscando el motor; `None` si no busca o se le ha pedido parar.
    current: Option<Request>,
}

impl Engine {
    pub fn start(path: &Path, ctx: &egui::Context) -> io::Result<Self> {
        let mut child = Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().expect("stdin redirigido");
        let stdout = child.stdout.take().expect("stdout redirigido");
        let shared = Arc::new(Mutex::new(Shared {
            phase: Phase::Starting,
            position: Chess::default(),
            accept: false,
            analysis: Analysis::default(),
            best: None,
            name: None,
        }));
        // Desde aquí, si algo falla, `Drop` cierra el proceso.
        let mut engine = Self {
            child,
            stdin,
            shared: Arc::clone(&shared),
            current: None,
        };
        let ctx = ctx.clone();
        thread::Builder::new()
            .name("uci".to_owned())
            .spawn(move || read_output(stdout, &shared, &ctx))?;
        engine.send("uci\nisready");
        Ok(engine)
    }

    /// Hace que el motor busque en `target`, o que pare si es `None`. Se puede llamar en
    /// cada cuadro: solo envía órdenes cuando algo ha cambiado.
    pub fn search(&mut self, target: Option<Request>) {
        let shared = Arc::clone(&self.shared);
        let mut shared = lock(&shared);
        match shared.phase {
            Phase::Starting | Phase::Exited => {}
            Phase::Searching => {
                if self.current.is_some() && self.current != target {
                    shared.accept = false;
                    shared.best = None;
                    shared.analysis = Analysis::default();
                    self.current = None;
                    self.send("stop");
                    // La búsqueda nueva empieza al recibir `bestmove` (fase `Idle`).
                }
            }
            Phase::Idle => {
                if self.current == target {
                    return;
                }
                shared.best = None;
                shared.analysis = Analysis::default();
                if let Some(request) = &target {
                    shared.phase = Phase::Searching;
                    shared.accept = true;
                    shared.position = request.position.clone();
                    let orders =
                        format!("{}\n{}\n{}", request.options, request.command, request.go);
                    self.send(&orders);
                }
                self.current = target;
            }
        }
    }

    pub fn phase(&self) -> Phase {
        lock(&self.shared).phase
    }

    /// Resultado de la última búsqueda pedida, si ya ha terminado. Solo se entrega una vez.
    pub fn take_best(&self) -> Option<(Move, Instant)> {
        lock(&self.shared).best.take()
    }

    pub fn name(&self) -> Option<String> {
        lock(&self.shared).name.clone()
    }

    pub fn analysis(&self) -> Analysis {
        lock(&self.shared).analysis.clone()
    }

    fn send(&mut self, orders: &str) {
        // Si el motor ha terminado, el hilo lector lo detecta y pasa a `Exited`.
        let _ = writeln!(self.stdin, "{orders}").and_then(|()| self.stdin.flush());
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read_output(stdout: ChildStdout, shared: &Mutex<Shared>, ctx: &egui::Context) {
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let mut shared = lock(shared);
        match line.split_whitespace().next() {
            Some("id") => {
                if let Some(name) = line.strip_prefix("id name ") {
                    shared.name = Some(name.trim().to_owned());
                }
            }
            Some("readyok" | "bestmove") => {
                if shared.accept
                    && let Some(uci) = line.strip_prefix("bestmove ")
                {
                    let mv = uci.split_whitespace().next().and_then(|uci| {
                        let uci = uci.parse::<UciMove>().ok()?;
                        uci.to_move(&shared.position).ok()
                    });
                    shared.best = mv.map(|mv| (mv, Instant::now()));
                }
                shared.phase = Phase::Idle;
                drop(shared);
                ctx.request_repaint();
            }
            Some("info") if shared.accept => {
                let Some(info) = parse_info(&line, &shared.position) else {
                    continue;
                };
                shared.analysis.nps = info.nps;
                let lines = &mut shared.analysis.lines;
                if let Some(slot) = lines.get_mut(info.index) {
                    *slot = info.line;
                } else if info.index == lines.len() {
                    lines.push(info.line);
                }
                drop(shared);
                ctx.request_repaint_after(REPAINT_INTERVAL);
            }
            _ => {}
        }
    }
    lock(shared).phase = Phase::Exited;
    ctx.request_repaint();
}

struct Info {
    index: usize,
    nps: u64,
    line: Line,
}

/// Interpreta `info … multipv N score … pv …`. Devuelve `None` si no trae una línea
/// completa o si la puntuación es solo una cota.
fn parse_info(text: &str, position: &Chess) -> Option<Info> {
    let mut tokens = text.split_whitespace().skip(1);
    let (mut depth, mut index, mut nps, mut score) = (0, 0, 0, None);
    while let Some(token) = tokens.next() {
        match token {
            "depth" => depth = tokens.next()?.parse().ok()?,
            "multipv" => index = tokens.next()?.parse::<usize>().ok()?.checked_sub(1)?,
            "nps" => nps = tokens.next()?.parse().ok()?,
            "score" => {
                let kind = tokens.next()?;
                let value: i32 = tokens.next()?.parse().ok()?;
                score = Some(white_score(kind, value, position.turn())?);
            }
            "lowerbound" | "upperbound" | "string" => return None,
            "pv" => {
                let (pv, san) = pv_to_san(tokens, position)?;
                let line = Line {
                    depth,
                    score: score?,
                    best: pv[0],
                    pv,
                    san,
                };
                return Some(Info { index, nps, line });
            }
            _ => {}
        }
    }
    None
}

/// UCI puntúa para el bando que mueve; aquí se pasa al punto de vista de las blancas.
fn white_score(kind: &str, value: i32, turn: Color) -> Option<Score> {
    match kind {
        "cp" => Some(Score::Cp(turn.fold_wb(value, -value))),
        "mate" => Some(Score::Mate {
            winner: if value > 0 { turn } else { !turn },
            moves: value.unsigned_abs(),
        }),
        _ => None,
    }
}

fn pv_to_san<'a>(
    moves: impl Iterator<Item = &'a str>,
    position: &Chess,
) -> Option<(Vec<Move>, String)> {
    let mut pos = position.clone();
    let mut pv = Vec::new();
    let mut san = String::new();
    for uci in moves.take(MAX_PLIES) {
        let Some(mv) = uci
            .parse::<UciMove>()
            .ok()
            .and_then(|m| m.to_move(&pos).ok())
        else {
            break;
        };
        if !san.is_empty() {
            san.push(' ');
        }
        if pos.turn().is_white() {
            san.push_str(&format!("{}. ", pos.fullmoves()));
        } else if pv.is_empty() {
            san.push_str(&format!("{}… ", pos.fullmoves()));
        }
        pv.push(mv);
        SanPlus::from_move_and_play_unchecked(&mut pos, mv).append_to_string(&mut san);
    }
    (!pv.is_empty()).then_some((pv, san))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config, game::Game};
    use shakmaty::{CastlingMode, Square, fen::Fen};

    fn position(fen: &str) -> Chess {
        let fen: Fen = fen.parse().unwrap();
        fen.into_position(CastlingMode::Standard).unwrap()
    }

    #[test]
    fn parses_line_from_black_side() {
        let pos = position("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1");
        let info = parse_info(
            "info depth 16 seldepth 30 multipv 2 score cp -32 nodes 9 nps 730727 time 4 pv e7e5 g1f3 b8c6",
            &pos,
        )
        .unwrap();
        assert_eq!((info.index, info.nps, info.line.depth), (1, 730_727, 16));
        assert_eq!(info.line.score, Score::Cp(32));
        assert_eq!(info.line.best.to(), Square::E5);
        assert_eq!(info.line.san, "1… e5 2. Nf3 Nc6");
    }

    #[test]
    fn ignores_bounds_and_lines_without_moves() {
        let pos = Chess::default();
        for text in [
            "info string NNUE evaluation",
            "info depth 0 score mate 0",
            "info depth 9 multipv 1 score cp 20 upperbound nps 1 pv e2e4",
            "info depth 9 multipv 1 score cp 20 nps 1 pv e2e5",
        ] {
            assert!(parse_info(text, &pos).is_none(), "{text}");
        }
    }

    #[test]
    fn scores() {
        let mate = white_score("mate", -3, Color::White).unwrap();
        assert_eq!((mate.short().as_str(), mate.white_share()), ("#-3", 0.0));
        let mate = white_score("mate", -3, Color::Black).unwrap();
        assert_eq!((mate.short().as_str(), mate.white_share()), ("#3", 1.0));
        assert_eq!(Score::Cp(35).short(), "+0.35");
        assert_eq!(Score::Cp(-120).short(), "-1.20");
        assert_eq!(Score::Cp(0).white_share(), 0.5);
        assert!(Score::Cp(300).white_share() > 0.7);
    }

    #[test]
    fn missing_engine_is_an_error() {
        let ctx = egui::Context::default();
        assert!(Engine::start(Path::new("/no/existe"), &ctx).is_err());
    }

    fn wait(engine: &mut Engine, request: &Request, done: impl Fn(&Analysis) -> bool) -> Analysis {
        let start = Instant::now();
        loop {
            engine.search(Some(request.clone()));
            let analysis = engine.analysis();
            if done(&analysis) {
                return analysis;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "{analysis:?}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Con el motor real; se omite si no está instalado.
    #[test]
    fn real_engine_follows_position_changes() {
        let path = Path::new(config::DEFAULT_ENGINE);
        if !path.exists() {
            eprintln!("omitida: no existe {}", path.display());
            return;
        }
        let mut engine = Engine::start(path, &egui::Context::default()).unwrap();
        let start = Game::new().analysis_request(3).unwrap();
        wait(&mut engine, &start, |a| {
            a.lines.len() == 3 && a.lines[0].depth >= 6
        });

        // Mate en una de las blancas, y cambios seguidos sin esperar respuesta.
        let mate = Game::from_position(position("7k/8/6K1/8/8/8/8/R7 w - - 0 1"))
            .analysis_request(1)
            .unwrap();
        engine.search(Some(mate.clone()));
        engine.search(Some(start));
        let analysis = wait(&mut engine, &mate, |a| !a.lines.is_empty());
        assert_eq!(analysis.lines[0].best.to(), Square::A8);
        assert_eq!(analysis.lines[0].score.short(), "#1");
        assert_eq!(analysis.lines[0].san, "1. Ra8#");

        engine.search(None);
        let start = Instant::now();
        while engine.phase() != Phase::Idle {
            assert!(start.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(5));
        }
        assert!(engine.analysis().lines.is_empty());
    }
}
