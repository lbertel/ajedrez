//! Ajustes del usuario en `~/.config/ajedrez/ajedrez.conf`, con líneas `clave = valor`.

use std::{env, fs, io, path::PathBuf};

pub const DEFAULT_ENGINE: &str = "/usr/bin/stockfish";
pub const MAX_LINES: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub engine: String,
    /// Líneas del análisis (MultiPV), de 1 a `MAX_LINES`.
    pub lines: usize,
    /// Código del idioma elegido; `None` para usar el del sistema.
    pub language: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            engine: DEFAULT_ENGINE.to_owned(),
            lines: 3,
            language: None,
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
                _ => {}
            }
        }
        config
    }

    fn to_text(&self) -> String {
        let mut text = format!("engine = {}\nlines = {}\n", self.engine, self.lines);
        if let Some(language) = &self.language {
            text.push_str(&format!("language = {language}\n"));
        }
        text
    }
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
