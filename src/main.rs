mod analysis;
mod app;
mod board;
mod config;
mod dialogs;
mod editor;
mod endgames;
mod engine;
mod files;
mod game;
mod i18n;
mod moves;
mod pgn;
mod pieces;
mod play;
mod review;
mod system_theme;
mod theme;

use eframe::egui::ViewportBuilder;

use app::App;
use config::Config;
use i18n::I18n;

fn main() -> eframe::Result {
    let config = Config::load();
    let i18n = I18n::from_system(config.language.as_deref());
    let title = i18n.tr("app-title");
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("ajedrez")
            .with_inner_size([1080.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            let mut app = App::new(config, i18n);
            app.follow_system_theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
