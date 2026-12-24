//! Panel del análisis en vivo.

use std::path::Path;

use eframe::egui::{self, RichText, Ui};
use shakmaty::Color;

use crate::{
    board::Overlay,
    config::{Config, MAX_LINES},
    engine::{Analysis, Engine, Phase, Score},
    game::{Game, Status, destination},
    i18n::I18n,
};

pub enum AnalysisResponse {
    None,
    ConfigChanged,
    OpenSettings,
}

/// El motor solo existe mientras el análisis está activo: al pausarlo se cierra el
/// proceso y se libera su memoria.
#[derive(Default)]
pub struct AnalysisView {
    engine: Option<Result<Engine, String>>,
    analysis: Analysis,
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

    pub fn stop(&mut self) {
        self.engine = None;
        self.analysis = Analysis::default();
    }

    pub fn start(&mut self, config: &Config, ctx: &egui::Context) {
        // Se cierra el motor anterior antes de abrir otro.
        self.engine = None;
        let engine = Engine::start(Path::new(&config.engine), ctx);
        self.engine = Some(engine.map_err(|err| err.to_string()));
    }

    /// Pide el análisis de la posición actual y recoge lo último que haya calculado.
    pub fn update(&mut self, game: &Game, lines: usize) {
        if let Some(Ok(engine)) = &mut self.engine {
            engine.search(game.analysis_request(lines));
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
            locked: false,
            arrow: best.and_then(|l| Some((l.best.from()?, destination(l.best)))),
        }
    }

    pub fn show(&self, ui: &mut Ui, i18n: &I18n, config: &mut Config) -> AnalysisResponse {
        let error = match &self.engine {
            Some(Err(err)) => Some(i18n.tr_with("engine-error", &[("error", err.as_str().into())])),
            Some(Ok(engine)) if engine.phase() == Phase::Exited => Some(i18n.tr("engine-exited")),
            _ => None,
        };
        if let Some(error) = error {
            ui.colored_label(ui.visuals().error_fg_color, error);
            return if ui.button(i18n.tr("action-settings")).clicked() {
                AnalysisResponse::OpenSettings
            } else {
                AnalysisResponse::None
            };
        }
        self.show_summary(ui, i18n);

        let mut response = AnalysisResponse::None;
        ui.horizontal(|ui| {
            ui.label(i18n.tr("analysis-lines"));
            for n in 1..=MAX_LINES {
                if ui
                    .selectable_value(&mut config.lines, n, n.to_string())
                    .changed()
                {
                    response = AnalysisResponse::ConfigChanged;
                }
            }
        });
        for line in &self.analysis.lines {
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                // Es texto, no controles: líneas a su altura natural.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.label(RichText::new(line.score.short()).strong());
                ui.label(&line.san);
            });
        }
        response
    }

    fn show_summary(&self, ui: &mut Ui, i18n: &I18n) {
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
