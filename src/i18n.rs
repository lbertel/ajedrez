//! Textos de la interfaz con Fluent: idiomas incluidos en el binario y del usuario.

use std::{borrow::Cow, env, fs, path::PathBuf};

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

use crate::config::user_dir;

const EMBEDDED: [(&str, &str); 2] = [
    ("en", include_str!("../locales/en/ajedrez.ftl")),
    ("es", include_str!("../locales/es/ajedrez.ftl")),
];

enum Source {
    Embedded(&'static str),
    File(PathBuf),
}

struct Language {
    id: LanguageIdentifier,
    /// Nombre para el selector (`language-name`).
    name: String,
    source: Source,
}

impl Language {
    fn new(id: LanguageIdentifier, source: Source) -> Option<Self> {
        let mut language = Self {
            name: id.to_string(),
            id,
            source,
        };
        if let Some(name) = message(&language.load()?, "language-name", None) {
            language.name = name;
        }
        Some(language)
    }

    fn load(&self) -> Option<FluentBundle<FluentResource>> {
        let text = match &self.source {
            Source::Embedded(text) => Cow::Borrowed(*text),
            Source::File(path) => match fs::read_to_string(path) {
                Ok(text) => Cow::Owned(text),
                Err(err) => {
                    eprintln!("{}: {err}", path.display());
                    return None;
                }
            },
        };
        // Con errores de sintaxis se aprovechan los textos que sí son válidos.
        let resource =
            FluentResource::try_new(text.into_owned()).unwrap_or_else(|(res, errors)| {
                for err in errors {
                    eprintln!("{}: {err}", self.id);
                }
                res
            });
        let mut bundle = FluentBundle::new(vec![self.id.clone()]);
        bundle.set_use_isolating(false);
        bundle.add_resource_overriding(resource);
        Some(bundle)
    }
}

fn message(
    bundle: &FluentBundle<FluentResource>,
    key: &str,
    args: Option<&FluentArgs>,
) -> Option<String> {
    let pattern = bundle.get_message(key)?.value()?;
    let mut errors = Vec::new();
    let text = bundle.format_pattern(pattern, args, &mut errors);
    errors.is_empty().then(|| text.into_owned())
}

pub struct I18n {
    languages: Vec<Language>,
    current: usize,
    bundle: FluentBundle<FluentResource>,
    /// Inglés, para los textos que falten en el idioma elegido.
    fallback: FluentBundle<FluentResource>,
}

impl I18n {
    /// Detecta los idiomas disponibles y elige `preferred`; si no, el del sistema, y si
    /// tampoco está, inglés.
    pub fn from_system(preferred: Option<&str>) -> Self {
        let dir = user_dir("XDG_DATA_HOME", ".local/share").map(|d| d.join("ajedrez/locales"));
        let mut i18n = Self::new(dir, system_locale().as_deref());
        let index = i18n
            .languages
            .iter()
            .position(|l| Some(l.id.to_string().as_str()) == preferred);
        if let Some(index) = index {
            i18n.select(index);
        }
        i18n
    }

    fn new(user_dir: Option<PathBuf>, locale: Option<&str>) -> Self {
        let mut languages: Vec<Language> = EMBEDDED
            .into_iter()
            .filter_map(|(id, text)| Language::new(id.parse().ok()?, Source::Embedded(text)))
            .collect();
        for entry in user_dir
            .and_then(|d| fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = entry.path().join("ajedrez.ftl");
            let id = entry.file_name().to_str().and_then(|s| s.parse().ok());
            let Some(id) = id.filter(|_| path.is_file()) else {
                continue;
            };
            if let Some(language) = Language::new(id, Source::File(path)) {
                // Un archivo del usuario sustituye al idioma incluido con el mismo código.
                languages.retain(|l| l.id != language.id);
                languages.push(language);
            }
        }
        languages.sort_by(|a, b| a.name.cmp(&b.name));

        let english = Language {
            id: "en".parse().expect("código de idioma válido"),
            name: String::new(),
            source: Source::Embedded(EMBEDDED[0].1),
        };
        let load_english = || english.load().expect("el inglés va en el binario");
        let current = locale
            .and_then(|l| best_match(&languages, l))
            .or_else(|| languages.iter().position(|l| l.id == english.id))
            .unwrap_or(0);
        Self {
            bundle: languages[current].load().unwrap_or_else(load_english),
            fallback: load_english(),
            languages,
            current,
        }
    }

    pub fn tr(&self, key: &str) -> String {
        self.format(key, None)
    }

    pub fn tr_with(&self, key: &str, args: &[(&str, FluentValue)]) -> String {
        self.format(key, Some(&args.iter().cloned().collect()))
    }

    fn format(&self, key: &str, args: Option<&FluentArgs>) -> String {
        message(&self.bundle, key, args)
            .or_else(|| message(&self.fallback, key, args))
            .unwrap_or_else(|| key.to_owned())
    }

    /// Código del idioma actual, para guardarlo en los ajustes.
    pub fn current_code(&self) -> String {
        self.languages[self.current].id.to_string()
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn language_names(&self) -> impl Iterator<Item = &str> {
        self.languages.iter().map(|l| l.name.as_str())
    }

    pub fn select(&mut self, index: usize) {
        if let Some(bundle) = self.languages.get(index).and_then(Language::load) {
            self.bundle = bundle;
            self.current = index;
        }
    }
}

/// Primera variable de idioma con valor, en el orden de precedencia de POSIX.
fn system_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|var| env::var(var).ok())
        .find(|value| !value.is_empty())
}

/// Busca `es_CO.UTF-8` como `es-CO`, luego `es` y luego cualquier otra variante de español.
fn best_match(languages: &[Language], locale: &str) -> Option<usize> {
    let id: LanguageIdentifier = locale.split(['.', '@']).next()?.parse().ok()?;
    let find = |f: &dyn Fn(&LanguageIdentifier) -> bool| languages.iter().position(|l| f(&l.id));
    find(&|l| *l == id)
        .or_else(|| find(&|l| l.language == id.language && l.region.is_none()))
        .or_else(|| find(&|l| l.language == id.language))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(ftl: &str) -> Vec<&str> {
        let mut keys: Vec<_> = ftl
            .lines()
            .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic()))
            .filter_map(|l| l.split_once(" =").map(|(key, _)| key))
            .collect();
        keys.sort_unstable();
        keys
    }

    #[test]
    fn embedded_languages_have_the_same_texts() {
        assert!(!keys(EMBEDDED[0].1).is_empty());
        assert_eq!(keys(EMBEDDED[0].1), keys(EMBEDDED[1].1));
    }

    #[test]
    fn system_language_with_english_as_default() {
        let title = |locale| I18n::new(None, locale).tr("app-title");
        assert_eq!(title(Some("es_CO.UTF-8")), "Ajedrez");
        assert_eq!(title(Some("en_US.UTF-8")), "Chess");
        assert_eq!(title(Some("ja_JP.UTF-8")), "Chess");
        assert_eq!(title(Some("C")), "Chess");
        assert_eq!(title(None), "Chess");
    }

    #[test]
    fn text_with_arguments() {
        let i18n = I18n::new(None, Some("es"));
        assert_eq!(
            i18n.tr_with("analysis-mate-white", &[("moves", 3.into())]),
            "Mate de las blancas en 3"
        );
    }

    #[test]
    fn user_language_falls_back_to_english() {
        let dir = env::temp_dir().join(format!("ajedrez-i18n-{}", std::process::id()));
        fs::create_dir_all(dir.join("fr")).unwrap();
        fs::write(
            dir.join("fr/ajedrez.ftl"),
            "language-name = Français\napp-title = Échecs\n",
        )
        .unwrap();
        let mut i18n = I18n::new(Some(dir.clone()), Some("fr_FR.UTF-8"));
        assert_eq!(i18n.tr("app-title"), "Échecs");
        assert_eq!(i18n.tr("action-undo"), "Undo");
        assert_eq!(i18n.tr("no-existe"), "no-existe");

        let spanish = i18n.language_names().position(|n| n == "Español").unwrap();
        i18n.select(spanish);
        assert_eq!(i18n.tr("action-undo"), "Deshacer");
        fs::remove_dir_all(dir).unwrap();
    }
}
