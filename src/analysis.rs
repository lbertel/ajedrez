//! Panel del análisis en vivo.

use std::path::Path;

use eframe::egui::{self, RichText, TextEdit, Ui};
use shakmaty::Color;

use crate::{
    board::Overlay,
    config::{Config, MAX_LINES},
    engine::{Analysis, Engine, Phase, Score},
    game::{Game, Status, destination},
    i18n::I18n,
};

/// El motor solo existe mientras el análisis está activo: al pausarlo se cierra el
/// proceso y se libera su memoria.
#[derive(Default)]
pub struct AnalysisView {
    engine: Option<Result<Engine, String>>,
    analysis: Analysis,
    /// Ruta del motor mientras se edita.
    path: String,
}

impl AnalysisView {
    pub fn is_active(&self) -> bool {
        self.engine.is_some()
    }

    pub fn toggle(&mut self, config: &Config, ctx: &egui::Context) {
        if self.engine.take().is_none() {
            self.start(config, ctx);
        }
        self.analysis = Analysis::default();
    }

    fn start(&mut self, config: &Config, ctx: &egui::Context) {
        self.path.clone_from(&config.engine);
        // Se cierra el motor anterior antes de abrir otro.
        self.engine = None;
        let engine = Engine::start(Path::new(&config.engine), ctx);
        self.engine = Some(engine.map_err(|err| err.to_string()));
    }

    /// Pide el análisis de la posición actual y recoge lo último que haya calculado.
    pub fn update(&mut self, game: &Game, lines: usize) {
        if let Some(Ok(engine)) = &mut self.engine {
            engine.analyse(game.analysis_request(lines));
            self.analysis = engine.analysis();
        }
    }

    /// Barra de ventaja y flecha para el tablero.
    pub fn overlay(&self, game: &Game) -> Overlay {
        if !self.is_active() {
            return Overlay::default();
        }
        let best = self.analysis.lines.first();
        let white_share = match game.status() {
            Status::ToMove { .. } => best.map_or(0.5, |line| line.score.white_share()),
            Status::Checkmate { winner } => f32::from(u8::from(winner.is_white())),
            _ => 0.5,
        };
        Overlay {
            white_share: Some(white_share),
            arrow: best.and_then(|l| Some((l.best.from()?, destination(l.best)))),
        }
    }

    /// Dibuja el panel. Devuelve `true` si ha cambiado `config`.
    pub fn show(&mut self, ui: &mut Ui, i18n: &I18n, config: &mut Config) -> bool {
        let mut changed = false;
        self.show_summary(ui, i18n);

        ui.horizontal(|ui| {
            ui.label(i18n.tr("analysis-lines"));
            for n in 1..=MAX_LINES {
                changed |= ui
                    .selectable_value(&mut config.lines, n, n.to_string())
                    .changed();
            }
        });
        ui.separator();

        for line in &self.analysis.lines {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(line.score.short()).strong());
                ui.label(&line.san);
            });
            ui.separator();
        }

        ui.label(i18n.tr("engine-path"));
        let edit = ui.add(
            TextEdit::singleline(&mut self.path)
                .id_salt("engine-path")
                .desired_width(f32::INFINITY),
        );
        let path = self.path.trim();
        if edit.lost_focus() && !path.is_empty() && path != config.engine {
            config.engine = path.to_owned();
            changed = true;
            self.start(config, ui.ctx());
        }
        changed
    }

    fn show_summary(&self, ui: &mut Ui, i18n: &I18n) {
        let error = match &self.engine {
            Some(Err(err)) => Some(i18n.tr_with("engine-error", &[("error", err.as_str().into())])),
            Some(Ok(engine)) if engine.phase() == Phase::Exited => Some(i18n.tr("engine-exited")),
            _ => None,
        };
        if let Some(error) = error {
            ui.colored_label(ui.visuals().error_fg_color, error);
            return;
        }
        let Some(best) = self.analysis.lines.first() else {
            ui.heading("–");
            ui.label("");
            return;
        };
        let score = match best.score {
            Score::Cp(_) => best.score.short(),
            Score::Mate { winner, moves } => {
                let key = match winner {
                    Color::White => "analysis-mate-white",
                    Color::Black => "analysis-mate-black",
                };
                i18n.tr_with(key, &[("moves", moves.into())])
            }
        };
        ui.heading(score);
        let speed = self.analysis.nps / 1000;
        ui.label(i18n.tr_with(
            "analysis-progress",
            &[("depth", best.depth.into()), ("speed", speed.into())],
        ));
    }
}
