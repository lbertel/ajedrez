//! Partida contra el motor: turnos, reloj, tablas y abandono.

use std::{
    hash::{BuildHasher, RandomState},
    path::Path,
    time::{Duration, Instant},
};

use eframe::egui;
use shakmaty::{ByColor, Color, Move, Position};

use crate::{
    engine::{Engine, Phase, Request, Score},
    game::{Game, NodeId, Status},
};

pub const MAX_LEVEL: u8 = 20;
pub const MIN_ELO: u16 = 1320;
pub const MAX_ELO: u16 = 3190;
/// Tiempo del motor por jugada cuando se juega sin reloj.
const MOVE_TIME: Duration = Duration::from_secs(1);
/// Jugada a partir de la cual el motor acepta tablas en una posición igualada.
const DRAW_MIN_MOVE: u32 = 30;
/// Ventaja, en centipeones, por debajo de la que la posición se considera igualada.
const DRAW_MARGIN: i32 = 20;
/// Desventaja, en centipeones, a partir de la que una posición se da por perdida.
const LOST_MARGIN: i32 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    White,
    Black,
    Random,
}

impl Side {
    pub fn pick(self) -> Color {
        match self {
            Side::White => Color::White,
            Side::Black => Color::Black,
            // Las claves de `RandomState` son aleatorias: evita depender de `rand`.
            Side::Random => Color::from_white(RandomState::new().hash_one(0) & 1 == 0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    /// `Skill Level`, de 0 a `MAX_LEVEL`.
    Level(u8),
    /// `UCI_Elo`, de `MIN_ELO` a `MAX_ELO`.
    Elo(u16),
}

impl Strength {
    fn uci_options(self) -> String {
        match self {
            Strength::Level(level) => format!(
                "setoption name UCI_LimitStrength value false\nsetoption name Skill Level value {level}"
            ),
            Strength::Elo(elo) => format!(
                "setoption name UCI_LimitStrength value true\nsetoption name UCI_Elo value {elo}"
            ),
        }
    }
}

/// Segundos por jugador e incremento por jugada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeControl {
    pub base: u32,
    pub increment: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub side: Side,
    pub strength: Strength,
    pub time: Option<TimeControl>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            side: Side::White,
            strength: Strength::Level(5),
            time: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Clock {
    left: ByColor<Duration>,
    increment: Duration,
    /// Bando al que le corre el tiempo y desde cuándo. Parado hasta la primera jugada.
    running: Option<(Color, Instant)>,
}

impl Clock {
    fn new(time: TimeControl) -> Self {
        let base = Duration::from_secs(time.base.into());
        Self {
            left: ByColor {
                black: base,
                white: base,
            },
            increment: Duration::from_secs(time.increment.into()),
            running: None,
        }
    }

    pub fn left(&self, color: Color, now: Instant) -> Duration {
        let left = *self.left.get(color);
        match self.running {
            Some((turn, since)) if turn == color => {
                left.saturating_sub(now.saturating_duration_since(since))
            }
            _ => left,
        }
    }

    pub fn is_running(&self, color: Color) -> bool {
        self.running.is_some_and(|(turn, _)| turn == color)
    }

    fn stop(&mut self, now: Instant) {
        if let Some((turn, _)) = self.running {
            *self.left.get_mut(turn) = self.left(turn, now);
            self.running = None;
        }
    }

    /// `mover` acaba de jugar: le suma el incremento y pone en marcha al otro bando.
    fn press(&mut self, mover: Color, now: Instant) {
        if self.is_running(mover) {
            self.stop(now);
            *self.left.get_mut(mover) += self.increment;
        }
        self.running = Some((!mover, now));
    }

    /// Bando que ha agotado su tiempo.
    fn expired(&self, now: Instant) -> Option<Color> {
        let (turn, _) = self.running?;
        self.left(turn, now).is_zero().then_some(turn)
    }

    /// Tiempo hasta que cambie el texto del reloj en marcha.
    fn next_tick(&self, now: Instant) -> Option<Duration> {
        let (turn, _) = self.running?;
        let left = self.left(turn, now);
        let step = if left < SHOW_TENTHS { 100 } else { 1000 };
        let rest = left.as_millis() as u64 % step;
        Some(Duration::from_millis(rest + 1))
    }
}

const SHOW_TENTHS: Duration = Duration::from_secs(20);

/// `1:05:00`, `4:59` o `0:09.3` cuando queda poco.
pub fn format_time(left: Duration) -> String {
    let seconds = left.as_secs();
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else if left < SHOW_TENTHS {
        format!("{minutes}:{rest:02}.{}", left.subsec_millis() / 100)
    } else {
        format!("{minutes}:{rest:02}")
    }
}

/// Cómo ha terminado la partida.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Board(Status),
    Resigned(Color),
    /// Se le ha acabado el tiempo a este bando.
    Time(Color),
    /// Se ha acabado el tiempo, pero el rival no tiene piezas para dar mate.
    TimeDraw,
    Agreement,
    EngineFailed(String),
}

impl Ending {
    fn pgn_result(&self) -> &'static str {
        let win = |winner: Color| winner.fold_wb("1-0", "0-1");
        match self {
            Ending::Board(Status::Checkmate { winner }) => win(*winner),
            Ending::Resigned(loser) | Ending::Time(loser) => win(!*loser),
            Ending::Board(_) | Ending::TimeDraw | Ending::Agreement => "1/2-1/2",
            Ending::EngineFailed(_) => "*",
        }
    }

    fn pgn_termination(&self) -> &'static str {
        match self {
            Ending::Time(_) | Ending::TimeDraw => "time forfeit",
            Ending::EngineFailed(_) => "abandoned",
            _ => "normal",
        }
    }
}

pub struct Match {
    /// `None` cuando la partida ha terminado: el proceso se cierra enseguida.
    engine: Option<Engine>,
    engine_name: String,
    human: Color,
    settings: Settings,
    clock: Option<Clock>,
    /// Última posición de la partida; se puede mirar otra mientras tanto.
    tip: NodeId,
    /// Búsqueda del turno del motor. Se guarda porque incluye el tiempo restante.
    search: Option<Request>,
    last_score: Option<Score>,
    /// El motor ya ha rechazado tablas en este turno.
    declined: bool,
    ending: Option<Ending>,
}

impl Match {
    /// Empieza en la posición inicial de `game`, que no debe tener jugadas.
    pub fn start(
        game: &mut Game,
        settings: Settings,
        engine_path: &Path,
        human_name: &str,
        ctx: &egui::Context,
    ) -> Self {
        let human = settings.side.pick();
        let engine_name = engine_path
            .file_stem()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let mut this = Self {
            engine: None,
            engine_name,
            human,
            settings,
            clock: settings.time.map(Clock::new),
            tip: game.current(),
            search: None,
            last_score: None,
            declined: false,
            ending: None,
        };
        game.set_header(human.fold_wb("White", "Black"), human_name);
        game.set_header(human.fold_wb("Black", "White"), &this.engine_name);
        let time = settings.time.map_or_else(
            || "-".to_owned(),
            |time| format!("{}+{}", time.base, time.increment),
        );
        game.set_header("TimeControl", &time);
        match Engine::start(engine_path, ctx) {
            Ok(engine) => this.engine = Some(engine),
            Err(err) => this.finish(game, Ending::EngineFailed(err.to_string()), Instant::now()),
        }
        this
    }

    pub fn human(&self) -> Color {
        self.human
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    pub fn engine_name(&self) -> &str {
        &self.engine_name
    }

    pub fn clock(&self) -> Option<&Clock> {
        self.clock.as_ref()
    }

    pub fn ending(&self) -> Option<&Ending> {
        self.ending.as_ref()
    }

    /// Ha terminado y se está mirando la última posición.
    pub fn can_show_ending(&self, game: &Game) -> bool {
        self.ending.is_some() && game.current() == self.tip
    }

    pub fn is_human_turn(&self, game: &Game) -> bool {
        self.ending.is_none() && game.position_at(self.tip).turn() == self.human
    }

    /// Se puede mover en el tablero: es el turno y se está mirando la última posición.
    pub fn can_move(&self, game: &Game) -> bool {
        self.is_human_turn(game) && game.current() == self.tip
    }

    /// Avanza la partida. Hay que llamarla a menudo, también con la ventana oculta.
    /// Devuelve si ha cambiado algo.
    pub fn update(&mut self, game: &mut Game, now: Instant) -> bool {
        let Some(engine) = &mut self.engine else {
            return false;
        };
        if let Some(name) = engine.name()
            && name != self.engine_name
        {
            game.set_header(self.human.fold_wb("Black", "White"), &name);
            self.engine_name = name;
        }
        if engine.phase() == Phase::Exited {
            self.finish(game, Ending::EngineFailed(String::new()), now);
            return true;
        }

        let mut best = None;
        if game.position_at(self.tip).turn() == self.human {
            engine.search(None);
        } else {
            let search = self.search.get_or_insert_with(|| {
                let options = format!(
                    "setoption name Move Overhead value 100\n{}",
                    self.settings.strength.uci_options()
                );
                game.search_request(self.tip, options, go_command(self.clock.as_ref(), now))
            });
            engine.search(Some(search.clone()));
            best = engine.take_best();
            if best.is_some() {
                self.last_score = engine.analysis().lines.first().map(|line| line.score);
            }
        }
        // La jugada cuenta desde que el motor la dio, aunque se recoja más tarde.
        if let Some((mv, at)) = best
            && !self.check_time(game, at)
        {
            self.play(game, mv, at);
            return true;
        }
        self.check_time(game, now)
    }

    /// Juega la jugada de la persona. Devuelve `false` si no le toca o no es legal.
    pub fn human_move(&mut self, game: &mut Game, mv: Move, now: Instant) -> bool {
        self.can_move(game) && !self.check_time(game, now) && self.play(game, mv, now)
    }

    fn play(&mut self, game: &mut Game, mv: Move, at: Instant) -> bool {
        let mover = game.position_at(self.tip).turn();
        let Some(node) = game.add_move(self.tip, mv) else {
            return false;
        };
        self.tip = node;
        self.search = None;
        self.declined = false;
        game.go_to(node);
        if let Some(clock) = &mut self.clock {
            clock.press(mover, at);
        }
        let status = game.status_at(node);
        if status.is_over() {
            self.finish(game, Ending::Board(status), at);
        }
        true
    }

    fn check_time(&mut self, game: &mut Game, now: Instant) -> bool {
        let Some(loser) = self.clock.as_ref().and_then(|clock| clock.expired(now)) else {
            return false;
        };
        let cannot_win = game.position_at(self.tip).has_insufficient_material(!loser);
        let ending = if cannot_win {
            Ending::TimeDraw
        } else {
            Ending::Time(loser)
        };
        self.finish(game, ending, now);
        true
    }

    fn finish(&mut self, game: &mut Game, ending: Ending, now: Instant) {
        if let Some(clock) = &mut self.clock {
            clock.stop(now);
        }
        game.set_header("Result", ending.pgn_result());
        game.set_header("Termination", ending.pgn_termination());
        self.engine = None;
        self.search = None;
        self.ending = Some(ending);
    }

    pub fn resign(&mut self, game: &mut Game, now: Instant) {
        if self.ending.is_none() {
            self.finish(game, Ending::Resigned(self.human), now);
        }
    }

    /// Solo se ofrecen en el turno propio, y una vez por jugada.
    pub fn can_offer_draw(&self, game: &Game) -> bool {
        self.is_human_turn(game) && !self.declined && self.last_score.is_some()
    }

    /// Devuelve si el motor acepta: cuando va peor, o si está igualada y avanzada.
    pub fn offer_draw(&mut self, game: &mut Game, now: Instant) -> bool {
        if !self.can_offer_draw(game) {
            return false;
        }
        let move_number = game.position_at(self.tip).fullmoves().get();
        let accepts = self
            .last_score
            .is_some_and(|score| accepts_draw(score, !self.human, move_number));
        if accepts {
            self.finish(game, Ending::Agreement, now);
        } else {
            self.declined = true;
        }
        accepts
    }

    /// Da las tablas a quien ha aguantado `moves` jugadas propias sin quedar perdido.
    pub fn draw_if_held(&mut self, game: &mut Game, moves: u32, now: Instant) -> bool {
        let played = game.position_at(self.tip).fullmoves().get() - game.start().fullmoves().get();
        let holds = self.is_human_turn(game)
            && played >= moves
            && self.last_score.is_some_and(|score| match score {
                Score::Mate { winner, .. } => winner == self.human,
                Score::Cp(cp) => self.human.fold_wb(cp, -cp) > -LOST_MARGIN,
            });
        if holds {
            self.finish(game, Ending::Agreement, now);
        }
        holds
    }

    /// Se puede retirar la última jugada propia; con reloj no, porque no sería justo.
    pub fn can_take_back(&self, game: &Game) -> bool {
        self.ending.is_none() && self.clock.is_none() && self.last_human_move(game).is_some()
    }

    pub fn take_back(&mut self, game: &mut Game) {
        if !self.can_take_back(game) {
            return;
        }
        if let Some(node) = self.last_human_move(game)
            && let Some(parent) = game.parent(node)
        {
            game.remove(node);
            game.go_to(parent);
            self.tip = parent;
            self.search = None;
            self.declined = false;
        }
    }

    fn last_human_move(&self, game: &Game) -> Option<NodeId> {
        let mut node = self.tip;
        loop {
            let parent = game.parent(node)?;
            if game.position_at(parent).turn() == self.human {
                return Some(node);
            }
            node = parent;
        }
    }

    /// Cuándo hay que volver a dibujar para que el reloj esté al día.
    pub fn next_tick(&self, now: Instant) -> Option<Duration> {
        self.clock.as_ref()?.next_tick(now)
    }
}

fn accepts_draw(score: Score, engine: Color, move_number: u32) -> bool {
    match score {
        Score::Mate { winner, .. } => winner != engine,
        Score::Cp(cp) => {
            let advantage = engine.fold_wb(cp, -cp);
            advantage < -DRAW_MARGIN || (advantage <= DRAW_MARGIN && move_number >= DRAW_MIN_MOVE)
        }
    }
}

fn go_command(clock: Option<&Clock>, now: Instant) -> String {
    // En la primera jugada el reloj aún no corre: no tiene sentido hacer esperar.
    match clock.filter(|clock| clock.running.is_some()) {
        None => format!("go movetime {}", MOVE_TIME.as_millis()),
        Some(clock) => {
            // Con 0 algunos motores entienden que no hay límite.
            let left = |color| clock.left(color, now).as_millis().max(1);
            let increment = clock.increment.as_millis();
            format!(
                "go wtime {} btime {} winc {increment} binc {increment}",
                left(Color::White),
                left(Color::Black),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config, pgn};
    use shakmaty::{Square, san::San};

    const SECOND: Duration = Duration::from_secs(1);

    /// Partida sin proceso: las jugadas del motor se dan a mano con `play`.
    fn offline(game: &Game, human: Color, time: Option<TimeControl>) -> Match {
        Match {
            engine: None,
            engine_name: String::new(),
            human,
            settings: Settings {
                time,
                ..Settings::default()
            },
            clock: time.map(Clock::new),
            tip: game.current(),
            search: None,
            last_score: None,
            declined: false,
            ending: None,
        }
    }

    fn mv(game: &Game, san: &str) -> Move {
        let san: San = san.parse().unwrap();
        san.to_move(game.position()).unwrap()
    }

    fn play_all(game: &mut Game, m: &mut Match, sans: &str, now: Instant) {
        for san in sans.split_whitespace() {
            let mv = mv(game, san);
            assert!(m.play(game, mv, now), "{san}");
        }
    }

    #[test]
    fn clock_runs_after_the_first_move_and_adds_increment() {
        let start = Instant::now();
        let mut clock = Clock::new(TimeControl {
            base: 60,
            increment: 2,
        });
        assert_eq!(clock.left(Color::White, start + 30 * SECOND), 60 * SECOND);
        clock.press(Color::White, start);
        assert_eq!(clock.left(Color::White, start), 60 * SECOND);
        assert_eq!(clock.left(Color::Black, start + 10 * SECOND), 50 * SECOND);
        clock.press(Color::Black, start + 10 * SECOND);
        assert_eq!(clock.left(Color::Black, start + 20 * SECOND), 52 * SECOND);
        assert_eq!(clock.expired(start + 69 * SECOND), None);
        assert_eq!(clock.expired(start + 70 * SECOND), Some(Color::White));
    }

    #[test]
    fn engine_limits() {
        let now = Instant::now();
        assert_eq!(go_command(None, now), "go movetime 1000");
        let mut clock = Clock::new(TimeControl {
            base: 60,
            increment: 2,
        });
        assert_eq!(go_command(Some(&clock), now), "go movetime 1000");
        clock.press(Color::White, now);
        assert_eq!(
            go_command(Some(&clock), now + 10 * SECOND),
            "go wtime 60000 btime 50000 winc 2000 binc 2000"
        );
    }

    #[test]
    fn time_format() {
        assert_eq!(format_time(3900 * SECOND), "1:05:00");
        assert_eq!(format_time(299 * SECOND), "4:59");
        assert_eq!(format_time(Duration::from_millis(9340)), "0:09.3");
    }

    #[test]
    fn losing_on_time_and_draw_without_mating_material() {
        let time = Some(TimeControl {
            base: 10,
            increment: 0,
        });
        let now = Instant::now();
        let mut game = Game::new();
        let mut m = offline(&game, Color::Black, time);
        play_all(&mut game, &mut m, "e4", now);
        assert!(!m.check_time(&mut game, now + 9 * SECOND));
        let e5 = mv(&game, "e5");
        assert!(!m.human_move(&mut game, e5, now + 11 * SECOND));
        assert_eq!(m.ending(), Some(&Ending::Time(Color::Black)));
        assert_eq!(game.header("Result"), Some("1-0"));

        let position = pgn::parse_fen("4k3/4p3/8/8/8/8/8/4K3 w - - 0 1").unwrap();
        let mut game = Game::from_position(position.unwrap());
        let mut m = offline(&game, Color::Black, time);
        play_all(&mut game, &mut m, "Ke2", now);
        assert!(m.check_time(&mut game, now + 10 * SECOND));
        assert_eq!(m.ending(), Some(&Ending::TimeDraw));
    }

    #[test]
    fn checkmate_and_resignation_set_the_result() {
        let now = Instant::now();
        let mut game = Game::new();
        let mut m = offline(&game, Color::White, None);
        play_all(&mut game, &mut m, "f3 e5 g4 Qh4", now);
        assert_eq!(game.header("Result"), Some("0-1"));
        assert!(!m.can_move(&game) && !m.can_take_back(&game));

        let mut game = Game::new();
        let mut m = offline(&game, Color::Black, None);
        m.resign(&mut game, now);
        assert_eq!(game.header("Result"), Some("1-0"));
    }

    #[test]
    fn take_back_removes_the_last_human_move() {
        let now = Instant::now();
        let mut game = Game::new();
        let mut m = offline(&game, Color::White, None);
        assert!(!m.can_take_back(&game));
        play_all(&mut game, &mut m, "e4 e5 Nf3 Nc6", now);
        m.take_back(&mut game);
        assert_eq!(game.last_move().unwrap().to(), Square::E5);
        assert!(m.can_move(&game) && !game.can_redo());
        // Mientras el motor piensa solo se retira la jugada propia.
        play_all(&mut game, &mut m, "Nc3", now);
        m.take_back(&mut game);
        assert_eq!(game.last_move().unwrap().to(), Square::E5);
        assert!(pgn::write_game(&game).ends_with("1. e4 e5 *\n"));
    }

    #[test]
    fn looking_back_locks_the_board() {
        let now = Instant::now();
        let mut game = Game::new();
        let mut m = offline(&game, Color::White, None);
        play_all(&mut game, &mut m, "e4 e5", now);
        game.undo();
        assert!(m.is_human_turn(&game) && !m.can_move(&game));
        game.redo();
        assert!(m.can_move(&game));
    }

    #[test]
    fn draw_offers() {
        let black = Color::Black;
        assert!(!accepts_draw(Score::Cp(0), black, 10));
        assert!(accepts_draw(Score::Cp(0), black, 40));
        assert!(accepts_draw(Score::Cp(300), black, 10));
        assert!(!accepts_draw(Score::Cp(-300), black, 40));
        let mate = Score::Mate {
            winner: black,
            moves: 3,
        };
        assert!(!accepts_draw(mate, black, 40));
    }

    /// Con el motor real; se omite si no está instalado.
    #[test]
    fn real_engine_answers_and_mates() {
        let path = Path::new(config::DEFAULT_ENGINE);
        if !path.exists() {
            eprintln!("omitida: no existe {}", path.display());
            return;
        }
        let ctx = egui::Context::default();
        let run = |game: &mut Game, m: &mut Match, done: &dyn Fn(&Game, &Match) -> bool| {
            let start = Instant::now();
            while !done(game, m) {
                m.update(game, Instant::now());
                assert!(start.elapsed() < 20 * SECOND, "{:?}", m.ending());
                std::thread::sleep(Duration::from_millis(5));
            }
        };

        let settings = Settings {
            side: Side::White,
            strength: Strength::Elo(1500),
            time: Some(TimeControl {
                base: 5,
                increment: 0,
            }),
        };
        let mut game = Game::new();
        let mut m = Match::start(&mut game, settings, path, "Ana", &ctx);
        let e4 = mv(&game, "e4");
        assert!(m.human_move(&mut game, e4, Instant::now()));
        run(&mut game, &mut m, &|game, m| m.can_move(game));
        assert_eq!(game.position().fullmoves().get(), 2);
        assert_eq!(game.header("White"), Some("Ana"));
        assert!(game.header("Black").unwrap().starts_with("Stockfish"));

        let position = pgn::parse_fen("7k/8/6K1/8/8/8/8/R7 w - - 0 1").unwrap();
        let mut game = Game::from_position(position.unwrap());
        let settings = Settings {
            side: Side::Black,
            strength: Strength::Level(MAX_LEVEL),
            time: None,
        };
        let mut m = Match::start(&mut game, settings, path, "Ana", &ctx);
        run(&mut game, &mut m, &|_, m| m.ending().is_some());
        assert_eq!(game.header("Result"), Some("1-0"));
    }

    #[test]
    fn missing_engine_ends_the_game() {
        let mut game = Game::new();
        let ctx = egui::Context::default();
        let path = Path::new("/no/existe");
        let m = Match::start(&mut game, Settings::default(), path, "", &ctx);
        assert!(matches!(m.ending(), Some(Ending::EngineFailed(_))));
        assert!(!m.can_move(&game));
    }
}
