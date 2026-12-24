//! Aspecto general: fuente, tamaños, espacios y colores.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, TextStyle, Ui, vec2,
};

const ACCENT: Color32 = Color32::from_rgb(0x2b, 0x6c, 0xb0);
/// Altura mínima de los controles, cómoda para el ratón.
const CONTROL_HEIGHT: f32 = 28.0;

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.all_styles_mut(|style| {
        for (text, size) in [
            (TextStyle::Small, 12.0),
            (TextStyle::Body, 14.0),
            (TextStyle::Button, 14.0),
            (TextStyle::Monospace, 14.0),
            (TextStyle::Heading, 19.0),
        ] {
            style.text_styles.insert(text, FontId::proportional(size));
        }
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 4.0);
        style.spacing.interact_size.y = CONTROL_HEIGHT;
        // Texto con más contraste que el de egui.
        let text = if style.visuals.dark_mode {
            Color32::from_gray(210)
        } else {
            Color32::from_gray(40)
        };
        style.visuals.widgets.noninteractive.fg_stroke.color = text;
        style.visuals.selection.bg_fill = ACCENT;
        style.visuals.selection.stroke.color = Color32::WHITE;
        // El texto fijo no se selecciona: parecería un control.
        style.interaction.selectable_labels = false;
    });
}

/// DejaVu Sans para todo: abarca los alfabetos latino, griego y cirílico.
/// No se usa el feature `default_fonts` de egui.
pub fn fonts() -> FontDefinitions {
    const NAME: &str = "DejaVuSans";
    let mut fonts = FontDefinitions::empty();
    let data = FontData::from_static(include_bytes!("../assets/DejaVuSans.ttf"));
    fonts.font_data.insert(NAME.to_owned(), Arc::new(data));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![NAME.to_owned()]);
    }
    fonts
}

/// Botón de la acción principal; solo debe haber uno a la vista.
pub fn primary_button(text: String) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(ACCENT)
}

/// Texto secundario, legible en los dos temas.
pub fn secondary(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(ui.visuals().text_color().gamma_multiply(0.75))
}
