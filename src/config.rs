//! Ajustes del usuario en `~/.config/ajedrez/ajedrez.conf`, con líneas `clave = valor`.

use std::{env, fs, io, path::PathBuf};

use eframe::egui::ThemePreference;

use crate::{
    play::{MAX_ELO, MAX_LEVEL, MIN_ELO, Settings, Side, Strength, TimeControl},
    review::{self, Limit},
};

pub const DEFAULT_ENGINE: &str = "/usr/bin/stockfish";
pub const MAX_LINES: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub engine: String,
    /// Líneas del análisis (MultiPV), de 1 a `MAX_LINES`.
    pub lines: usize,
    /// Código del idioma elegido; `None` para usar el del sistema.
    pub language: Option<String>,
    pub theme: ThemePreference,
    /// Últimas opciones usadas para jugar contra el motor.
    pub play: Settings,
    /// Límite de la revisión automática.
    pub review: Limit,
    /// Finales de práctica ya resueltos.
    pub solved: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine: DEFAULT_ENGINE.to_owned(),
            lines: 3,
            language: None,
            theme: ThemePreference::System,
            play: Settings::default(),
            review: Limit::Depth(16),
            solved: Vec::new(),
        }
    }
}

impl Config {
    pub fn load() -> Self {
        path()
            .and_then(|p| fs::read_to_string(p).ok())
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        let write = || -> io::Result<()> {
            fs::create_dir_all(path.parent().unwrap_or(&path))?;
            fs::write(&path, self.to_text())
        };
        if let Err(err) = write() {
            eprintln!("{}: {err}", path.display());
        }
    }

    fn parse(text: &str) -> Self {
        let mut config = Self::default();
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "engine" if !value.is_empty() => config.engine = value.to_owned(),
                "lines" => {
                    if let Ok(lines) = value.parse::<usize>() {
                        config.lines = lines.clamp(1, MAX_LINES);
                    }
                }
                "language" if !value.is_empty() => config.language = Some(value.to_owned()),
                "theme" => {
                    config.theme = match value {
                        "light" => ThemePreference::Light,
                        "dark" => ThemePreference::Dark,
                        _ => ThemePreference::System,
                    }
                }
                "play-side" => {
                    config.play.side = match value {
                        "black" => Side::Black,
                        "random" => Side::Random,
                        _ => Side::White,
                    }
                }
                "play-strength" => {
                    if let Some(strength) = parse_strength(value) {
                        config.play.strength = strength;
                    }
                }
                "play-time" => config.play.time = parse_time(value),
                "review" => {
                    if let Some(limit) = parse_limit(value) {
                        config.review = limit;
                    }
                }
                "endgames" => {
                    config.solved = value.split_whitespace().map(str::to_owned).collect();
                }
                _ => {}
            }
        }
        config
    }

    fn to_text(&self) -> String {
        let mut text = format!("engine = {}\nlines = {}\n", self.engine, self.lines);
        let theme = match self.theme {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        };
        let side = match self.play.side {
            Side::White => "white",
            Side::Black => "black",
            Side::Random => "random",
        };
        let strength = match self.play.strength {
            Strength::Level(level) => format!("level {level}"),
            Strength::Elo(elo) => format!("elo {elo}"),
        };
        let time = match self.play.time {
            Some(time) => format!("{}+{}", time.base, time.increment),
            None => "none".to_owned(),
        };
        let review = match self.review {
            Limit::Depth(depth) => format!("depth {depth}"),
            Limit::Time(ms) => format!("time {ms}"),
        };
        text.push_str(&format!("review = {review}\n"));
        text.push_str(&format!(
            "theme = {theme}\nplay-side = {side}\nplay-strength = {strength}\nplay-time = {time}\n"
        ));
        if !self.solved.is_empty() {
            text.push_str(&format!("endgames = {}\n", self.solved.join(" ")));
        }
        if let Some(language) = &self.language {
            text.push_str(&format!("language = {language}\n"));
        }
        text
    }
}

fn parse_strength(value: &str) -> Option<Strength> {
    let (kind, number) = value.split_once(' ')?;
    let number: u16 = number.trim().parse().ok()?;
    match kind {
        "level" => Some(Strength::Level(number.min(MAX_LEVEL.into()) as u8)),
        "elo" => Some(Strength::Elo(number.clamp(MIN_ELO, MAX_ELO))),
        _ => None,
    }
}

fn parse_limit(value: &str) -> Option<Limit> {
    let (kind, number) = value.split_once(' ')?;
    let number: u32 = number.trim().parse().ok()?;
    match kind {
        "depth" => Some(Limit::Depth(
            number.clamp(review::MIN_DEPTH, review::MAX_DEPTH),
        )),
        "time" => Some(Limit::Time(
            number.clamp(review::MIN_TIME, review::MAX_TIME),
        )),
        _ => None,
    }
}

fn parse_time(value: &str) -> Option<TimeControl> {
    let (base, increment) = value.split_once('+')?;
    let base: u32 = base.trim().parse().ok()?;
    let increment = increment.trim().parse().ok()?;
    (base > 0).then_some(TimeControl { base, increment })
}

fn path() -> Option<PathBuf> {
    Some(user_dir("XDG_CONFIG_HOME", ".config")?.join("ajedrez/ajedrez.conf"))
}

/// Directorio XDG del usuario: la variable si es válida, o `default` dentro de `HOME`.
pub fn user_dir(var: &str, default: &str) -> Option<PathBuf> {
    env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(default)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let config = Config {
            engine: "/opt/mi motor=1".to_owned(),
            lines: 5,
            language: Some("es".to_owned()),
            theme: ThemePreference::Dark,
            play: Settings {
                side: Side::Random,
                strength: Strength::Elo(1800),
                time: Some(TimeControl {
                    base: 180,
                    increment: 2,
                }),
            },
            review: Limit::Time(750),
            solved: vec!["rook".to_owned(), "lucena".to_owned()],
        };
        assert_eq!(Config::parse(&config.to_text()), config);
    }

    #[test]
    fn invalid_values_use_defaults() {
        assert_eq!(
            Config::parse("lines = x\nengine =\nruido"),
            Config::default()
        );
        assert_eq!(Config::parse("lines = 99").lines, MAX_LINES);
    }
}
