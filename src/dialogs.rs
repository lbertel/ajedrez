//! Contenido de los diálogos. Todos se cierran con Escape y su acción principal,
//! abajo a la derecha, responde a Intro.

use std::path::Path;

use eframe::egui::{
    self, Align, Button, ComboBox, Context, Frame, Grid, Id, Key, Layout, Modal, RichText,
    ScrollArea, Slider, TextEdit, TextStyle, ThemePreference, Ui, Vec2, vec2,
};

use crate::{
    endgames::ENDGAMES,
    i18n::I18n,
    pgn::Entry,
    play::{MAX_ELO, MAX_LEVEL, MIN_ELO, Settings, Side, Strength, TimeControl},
    review::{self, Limit},
    theme::{danger_button, primary_button, secondary},
};

/// Respuesta de un diálogo en este cuadro; `None` mientras siga abierto.
pub type Answer<T> = Option<Result<T, Cancelled>>;

pub struct Cancelled;

const TIMES: [(u32, u32); 6] = [(60, 0), (180, 2), (300, 0), (600, 5), (900, 10), (1800, 0)];

/// Tamaño mínimo de los botones de los diálogos, fácil de acertar con el ratón.
const BUTTON_SIZE: Vec2 = vec2(92.0, 34.0);

/// Dibuja el diálogo; `content` devuelve la respuesta de sus propios botones.
fn dialog<T>(
    ctx: &Context,
    title: &str,
    width: f32,
    content: impl FnOnce(&mut Ui) -> Answer<T>,
) -> Answer<T> {
    let frame = Frame::popup(&ctx.global_style()).inner_margin(24);
    let modal = Modal::new(Id::unique("dialog"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.heading(title);
            ui.add_space(8.0);
            content(ui)
        });
    let closed = modal.should_close();
    modal.inner.or(closed.then_some(Err(Cancelled)))
}

/// Fila de botones alineada a la derecha, con el principal en el extremo. Los de `extra` van
/// a la izquierda, separados para no pulsarlos por error.
/// Devuelve `Some(Ok(()))` si se acepta.
fn buttons(
    ui: &mut Ui,
    i18n: &I18n,
    accept: &str,
    enabled: bool,
    extra: impl FnOnce(&mut Ui),
) -> Answer<()> {
    ui.add_space(18.0);
    let mut answer = None;
    let row = vec2(ui.available_width(), BUTTON_SIZE.y);
    ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
        // Intro acepta, salvo si hay un control con el foco que la use para lo suyo.
        let enter = !ui.egui_wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::Enter));
        let button = ui.add_enabled(
            enabled,
            primary_button(ui, i18n.tr(accept)).min_size(BUTTON_SIZE),
        );
        if button.clicked() || (enter && enabled) {
            answer = Some(Ok(()));
        }
        let cancel = Button::new(i18n.tr("action-cancel")).min_size(BUTTON_SIZE);
        if ui.add(cancel).clicked() {
            answer = Some(Err(Cancelled));
        }
        ui.with_layout(Layout::left_to_right(Align::Center), extra);
    });
    answer
}

pub struct PlayForm {
    side: Side,
    use_elo: bool,
    level: u8,
    elo: u16,
    time: Option<TimeControl>,
    pub from_current: bool,
    /// La posición del tablero no es la inicial y se puede jugar.
    can_use_current: bool,
}

impl PlayForm {
    pub fn new(settings: Settings, can_use_current: bool) -> Self {
        let (use_elo, level, elo) = match settings.strength {
            Strength::Level(level) => (false, level, 1500),
            Strength::Elo(elo) => (true, 5, elo),
        };
        Self {
            side: settings.side,
            use_elo,
            level,
            elo,
            time: settings.time,
            from_current: false,
            can_use_current,
        }
    }

    pub fn settings(&self) -> Settings {
        Settings {
            side: self.side,
            strength: if self.use_elo {
                Strength::Elo(self.elo)
            } else {
                Strength::Level(self.level)
            },
            time: self.time,
        }
    }

    pub fn show(&mut self, ctx: &Context, i18n: &I18n) -> Answer<()> {
        dialog(ctx, &i18n.tr("play-title"), 500.0, |ui| {
            Grid::new("play")
                .num_columns(2)
                .spacing([20.0, 14.0])
                .show(ui, |ui| self.fields(ui, i18n));
            buttons(ui, i18n, "action-start", true, |_| {})
        })
    }

    fn fields(&mut self, ui: &mut Ui, i18n: &I18n) {
        ui.spacing_mut().slider_width = 240.0;
        ui.label(i18n.tr("play-side"));
        ui.horizontal(|ui| {
            for (side, key) in [
                (Side::White, "side-white"),
                (Side::Black, "side-black"),
                (Side::Random, "side-random"),
            ] {
                ui.radio_value(&mut self.side, side, i18n.tr(key));
            }
        });
        ui.end_row();

        ui.label(i18n.tr("play-strength"));
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.use_elo, false, i18n.tr("strength-level"));
                ui.radio_value(&mut self.use_elo, true, i18n.tr("strength-elo"));
            });
            if self.use_elo {
                ui.add(Slider::new(&mut self.elo, MIN_ELO..=MAX_ELO).step_by(10.0));
                ui.label(secondary(ui, i18n.tr("strength-elo-hint")));
            } else {
                ui.add(Slider::new(&mut self.level, 0..=MAX_LEVEL));
                ui.label(secondary(ui, i18n.tr("strength-level-hint")));
            }
        });
        ui.end_row();

        ui.label(i18n.tr("play-time"));
        ui.vertical(|ui| {
            ui.radio_value(&mut self.time, None, i18n.tr("time-none"));
            ui.horizontal(|ui| {
                for (base, increment) in TIMES {
                    let time = Some(TimeControl { base, increment });
                    let text = format!("{}+{increment}", base / 60);
                    ui.selectable_value(&mut self.time, time, text);
                }
            });
            ui.label(secondary(ui, i18n.tr("time-hint")));
        });
        ui.end_row();

        ui.label(i18n.tr("play-position"));
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.from_current, false, i18n.tr("position-initial"));
            ui.add_enabled_ui(self.can_use_current, |ui| {
                ui.radio_value(&mut self.from_current, true, i18n.tr("position-current"))
                    .on_disabled_hover_text(i18n.tr("position-current-disabled"));
            });
        });
        ui.end_row();
    }
}

pub struct ReviewForm {
    use_time: bool,
    depth: u32,
    seconds: f32,
    /// Posiciones que se van a analizar.
    positions: usize,
}

impl ReviewForm {
    pub fn new(limit: Limit, positions: usize) -> Self {
        let (use_time, depth, ms) = match limit {
            Limit::Depth(depth) => (false, depth, 500),
            Limit::Time(ms) => (true, 16, ms),
        };
        Self {
            use_time,
            depth,
            seconds: ms as f32 / 1000.0,
            positions,
        }
    }

    pub fn limit(&self) -> Limit {
        if self.use_time {
            Limit::Time((self.seconds * 1000.0).round() as u32)
        } else {
            Limit::Depth(self.depth)
        }
    }

    pub fn show(&mut self, ctx: &Context, i18n: &I18n) -> Answer<()> {
        dialog(ctx, &i18n.tr("review-title"), 440.0, |ui| {
            ui.label(i18n.tr("review-text"));
            ui.add_space(8.0);
            ui.spacing_mut().slider_width = 260.0;
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.use_time, false, i18n.tr("review-by-depth"));
                ui.radio_value(&mut self.use_time, true, i18n.tr("review-by-time"));
            });
            if self.use_time {
                let range = review::MIN_TIME as f32 / 1000.0..=review::MAX_TIME as f32 / 1000.0;
                let slider = Slider::new(&mut self.seconds, range)
                    .step_by(0.1)
                    .suffix(" s");
                ui.add(slider);
                let total = (self.seconds * self.positions as f32).ceil() as u32;
                let time = format!("{}:{:02}", total / 60, total % 60);
                let text = i18n.tr_with("review-time-hint", &[("time", time.into())]);
                ui.label(secondary(ui, text));
            } else {
                let range = review::MIN_DEPTH..=review::MAX_DEPTH;
                ui.add(Slider::new(&mut self.depth, range));
                ui.label(secondary(ui, i18n.tr("review-depth-hint")));
            }
            buttons(ui, i18n, "action-start-review", true, |_| {})
        })
    }
}

pub struct SettingsForm {
    pub language: usize,
    pub theme: ThemePreference,
    pub engine: String,
}

impl SettingsForm {
    pub fn show(&mut self, ctx: &Context, i18n: &I18n) -> Answer<()> {
        dialog(ctx, &i18n.tr("settings-title"), 480.0, |ui| {
            Grid::new("settings")
                .num_columns(2)
                .spacing([20.0, 14.0])
                .show(ui, |ui| self.fields(ui, i18n));
            let valid = engine_path_is_valid(&self.engine);
            buttons(ui, i18n, "action-apply", valid, |_| {})
        })
    }

    fn fields(&mut self, ui: &mut Ui, i18n: &I18n) {
        ui.label(i18n.tr("settings-language"));
        let selected = i18n.language_names().nth(self.language).unwrap_or_default();
        ComboBox::from_id_salt("language")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (index, name) in i18n.language_names().enumerate() {
                    ui.selectable_value(&mut self.language, index, name);
                }
            });
        ui.end_row();

        ui.label(i18n.tr("settings-theme"));
        ui.horizontal(|ui| {
            for (theme, key) in [
                (ThemePreference::System, "theme-system"),
                (ThemePreference::Light, "theme-light"),
                (ThemePreference::Dark, "theme-dark"),
            ] {
                ui.radio_value(&mut self.theme, theme, i18n.tr(key));
            }
        });
        ui.end_row();

        ui.label(i18n.tr("settings-engine"));
        ui.vertical(|ui| {
            ui.add(TextEdit::singleline(&mut self.engine).desired_width(f32::INFINITY));
            if engine_path_is_valid(&self.engine) {
                ui.label(secondary(ui, i18n.tr("settings-engine-hint")));
            } else {
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, i18n.tr("settings-engine-missing"));
            }
        });
        ui.end_row();
    }
}

/// Un nombre sin `/` se busca en `PATH` al arrancar el motor.
fn engine_path_is_valid(path: &str) -> bool {
    let path = path.trim();
    !path.is_empty() && (!path.contains('/') || Path::new(path).is_file())
}

pub enum Unsaved {
    Save,
    Discard,
}

/// Aviso antes de perder los cambios de la partida entre `white` y `black`.
pub fn unsaved(
    ctx: &Context,
    i18n: &I18n,
    (white, black): (String, String),
    quitting: bool,
    can_save: bool,
) -> Answer<Unsaved> {
    let title = if quitting {
        "unsaved-title-quit"
    } else {
        "unsaved-title"
    };
    dialog(ctx, &i18n.tr(title), 460.0, |ui| {
        let args = [("white", white.into()), ("black", black.into())];
        ui.label(i18n.tr_with("unsaved-text", &args));
        ui.label(secondary(ui, i18n.tr("unsaved-warning")));
        let mut discard = false;
        let answer = buttons(ui, i18n, "action-save-file", can_save, |ui| {
            let button = danger_button(ui, i18n.tr("action-discard"));
            discard = ui.add(button.min_size(BUTTON_SIZE)).clicked();
        });
        if discard {
            return Some(Ok(Unsaved::Discard));
        }
        answer.map(|answer| answer.map(|()| Unsaved::Save))
    })
}

pub fn resign(ctx: &Context, i18n: &I18n) -> Answer<()> {
    dialog(ctx, &i18n.tr("resign-title"), 360.0, |ui| {
        ui.label(i18n.tr("resign-text"));
        buttons(ui, i18n, "action-resign", true, |_| {})
    })
}

pub fn shortcuts(ctx: &Context, i18n: &I18n, rows: &[(&str, String)]) -> Answer<()> {
    dialog(ctx, &i18n.tr("shortcuts-title"), 400.0, |ui| {
        Grid::new("shortcuts")
            .num_columns(2)
            .striped(true)
            .min_col_width(190.0)
            .show(ui, |ui| {
                for (key, shortcut) in rows {
                    ui.label(i18n.tr(key));
                    ui.label(secondary(ui, shortcut));
                    ui.end_row();
                }
            });
        ui.add_space(12.0);
        let close = ui
            .with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.button(i18n.tr("action-close")).clicked()
            })
            .inner;
        close.then_some(Ok(()))
    })
}

/// Lista de partidas de un archivo; responde con el índice de la elegida.
pub fn games(ctx: &Context, i18n: &I18n, entries: &[Entry]) -> Answer<usize> {
    let title = i18n.tr_with("games-title", &[("count", entries.len().into())]);
    dialog(ctx, &title, 520.0, |ui| {
        let mut answer = None;
        let height = ui.text_style_height(&TextStyle::Button) + 10.0;
        // Solo se crean las filas visibles: puede haber miles.
        ScrollArea::vertical()
            .max_height(420.0)
            .auto_shrink([false, true])
            .show_rows(ui, height, entries.len(), |ui, rows| {
                for entry in &entries[rows] {
                    let button = egui::Button::selectable(false, &entry.label).truncate();
                    if ui
                        .add_sized([ui.available_width(), height], button)
                        .clicked()
                    {
                        answer = Some(Ok(entry.index));
                    }
                }
            });
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(i18n.tr("action-cancel")).clicked() {
                answer = Some(Err(Cancelled));
            }
        });
        answer
    })
}

/// Lista de finales para practicar, con los ya resueltos marcados.
pub fn endgames(ctx: &Context, i18n: &I18n, solved: &[String]) -> Answer<usize> {
    let is_solved = |id: &str| solved.iter().any(|s| s == id);
    dialog(ctx, &i18n.tr("endgames-title"), 460.0, |ui| {
        let mut answer = None;
        let done = ENDGAMES.iter().filter(|e| is_solved(e.id)).count();
        let args = [("done", done.into()), ("total", ENDGAMES.len().into())];
        ui.label(secondary(ui, i18n.tr("endgames-text")));
        ui.label(secondary(ui, i18n.tr_with("endgames-progress", &args)));
        ui.add_space(4.0);
        let height = (ctx.content_rect().height() - 230.0).max(120.0);
        ScrollArea::vertical().max_height(height).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                let mut level = None;
                for (index, endgame) in ENDGAMES.iter().enumerate() {
                    if level != Some(endgame.level) {
                        level = Some(endgame.level);
                        ui.add_space(6.0);
                        ui.label(RichText::new(i18n.tr(endgame.level.key())).strong());
                    }
                    let mark = if is_solved(endgame.id) { "✔" } else { "○" };
                    let text = format!("{mark}  {}", i18n.tr(&endgame.name_key()));
                    let goal = secondary(ui, i18n.tr(endgame.goal.key()));
                    let button = Button::selectable(false, text).right_text(goal);
                    if ui.add(button).clicked() {
                        answer = Some(Ok(index));
                    }
                }
            });
        });
        ui.add_space(12.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let cancel = Button::new(i18n.tr("action-cancel")).min_size(BUTTON_SIZE);
            if ui.add(cancel).clicked() {
                answer = Some(Err(Cancelled));
            }
        });
        answer
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_path_validation() {
        assert!(engine_path_is_valid("stockfish"));
        assert!(!engine_path_is_valid("  "));
        assert!(!engine_path_is_valid("/no/existe"));
        assert!(!engine_path_is_valid("/usr/bin"));
    }
}
