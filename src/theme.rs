//! Aspecto general: fuente, tamaños, espacios y colores.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, Rgba, RichText, Stroke,
    TextStyle, ThemePreference, Ui, Visuals, vec2,
};

use crate::system_theme::Palette;

const ACCENT: Color32 = Color32::from_rgb(0x2b, 0x6c, 0xb0);
/// Altura mínima de los controles, cómoda para el ratón.
const CONTROL_HEIGHT: f32 = 28.0;
/// Contraste mínimo del texto (WCAG AA).
const MIN_CONTRAST: f32 = 4.5;

/// Colores del tablero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardColors {
    pub light: Color32,
    pub dark: Color32,
    pub arrow: Color32,
}

impl Default for BoardColors {
    /// Madera.
    fn default() -> Self {
        Self {
            light: Color32::from_rgb(0xec, 0xd9, 0xb9),
            dark: Color32::from_rgb(0xae, 0x89, 0x68),
            arrow: Color32::from_rgba_unmultiplied_const(0x20, 0x60, 0xc0, 0xb0),
        }
    }
}

impl BoardColors {
    fn from_palette(palette: &Palette) -> Self {
        let [r, g, b, _] = palette.peach.to_array();
        // Casillas claras y oscuras también en los temas claros, donde el texto es oscuro.
        let pale = if is_dark(palette) {
            palette.text
        } else {
            palette.base
        };
        Self {
            light: pale.lerp_to_gamma(Color32::WHITE, 0.3),
            dark: palette.blue.lerp_to_gamma(palette.surface2, 0.5),
            arrow: Color32::from_rgba_unmultiplied(r, g, b, 0xd0),
        }
    }

    pub fn get(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp(egui::Id::NULL))
            .unwrap_or_default()
    }
}

/// Fuente, tamaños y espacios, comunes a todos los temas.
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
        // El texto fijo no se selecciona: parecería un control.
        style.interaction.selectable_labels = false;
    });
    apply_colors(ctx, ThemePreference::System, None);
}

/// Colores según la preferencia. Con la del sistema se usa la paleta del escritorio, si la
/// hay; el tema claro y el oscuro son siempre los propios.
pub fn apply_colors(ctx: &egui::Context, theme: ThemePreference, palette: Option<&Palette>) {
    let palette = palette.filter(|_| theme == ThemePreference::System);
    let (theme, board) = match palette {
        Some(palette) if is_dark(palette) => {
            (ThemePreference::Dark, BoardColors::from_palette(palette))
        }
        Some(palette) => (ThemePreference::Light, BoardColors::from_palette(palette)),
        None => (theme, BoardColors::default()),
    };
    for (slot, dark) in [(egui::Theme::Dark, true), (egui::Theme::Light, false)] {
        ctx.style_mut_of(slot, |style| {
            style.visuals = palette.map_or_else(|| default_visuals(dark), palette_visuals);
        });
    }
    ctx.data_mut(|data| data.insert_temp(egui::Id::NULL, board));
    ctx.set_theme(theme);
}

fn base_visuals(dark: bool) -> Visuals {
    if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    }
}

fn default_visuals(dark: bool) -> Visuals {
    let mut visuals = base_visuals(dark);
    // Texto con más contraste que el de egui.
    visuals.widgets.noninteractive.fg_stroke.color =
        Color32::from_gray(if dark { 210 } else { 40 });
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke.color = Color32::WHITE;
    visuals
}

fn palette_visuals(palette: &Palette) -> Visuals {
    let Palette {
        base,
        surface0,
        surface1,
        surface2,
        text,
        blue,
        ..
    } = *palette;
    let dark = is_dark(palette);
    let strong = text.lerp_to_gamma(if dark { Color32::WHITE } else { Color32::BLACK }, 0.5);

    let mut visuals = base_visuals(dark);
    visuals.panel_fill = base;
    visuals.window_fill = base;
    visuals.window_stroke.color = surface2;
    visuals.extreme_bg_color = surface0;
    visuals.faint_bg_color = surface0;
    visuals.hyperlink_color = readable(blue, base, text);
    visuals.warn_fg_color = readable(palette.yellow, base, text);
    visuals.error_fg_color = readable(palette.red, base, text);
    visuals.selection.bg_fill = blue;
    // El color de la paleta que mejor se lee sobre el de acento.
    visuals.selection.stroke.color = if contrast(base, blue) > contrast(strong, blue) {
        base
    } else {
        strong
    };

    let widgets = &mut visuals.widgets;
    for (widget, fill, border, color) in [
        (&mut widgets.noninteractive, base, surface1, text),
        (&mut widgets.inactive, surface1, surface1, text),
        (&mut widgets.hovered, surface2, blue, strong),
        (&mut widgets.active, surface2, blue, strong),
        (&mut widgets.open, surface0, surface2, text),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke.color = border;
        widget.fg_stroke.color = color;
    }
    visuals
}

fn is_dark(palette: &Palette) -> bool {
    luminance(palette.base) < luminance(palette.text)
}

fn luminance(color: Color32) -> f32 {
    let color = Rgba::from(color);
    0.2126 * color.r() + 0.7152 * color.g() + 0.0722 * color.b()
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
    a.max(b) / a.min(b)
}

/// Acerca `color` al del texto lo justo para que se lea sobre `background`.
fn readable(color: Color32, background: Color32, text: Color32) -> Color32 {
    (0..=10)
        .map(|step| color.lerp_to_gamma(text, step as f32 / 10.0))
        .find(|&color| contrast(color, background) >= MIN_CONTRAST)
        .unwrap_or(text)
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
pub fn primary_button(ui: &Ui, text: String) -> egui::Button<'static> {
    let selection = &ui.visuals().selection;
    egui::Button::new(RichText::new(text).color(selection.stroke.color)).fill(selection.bg_fill)
}

/// Botón de una acción que pierde datos: solo texto y borde, para no competir con el principal.
pub fn danger_button(ui: &Ui, text: String) -> egui::Button<'static> {
    let color = ui.visuals().error_fg_color;
    egui::Button::new(RichText::new(text).color(color))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
}

/// Texto secundario, legible en los dos temas.
pub fn secondary(ui: &Ui, text: impl Into<String>) -> RichText {
    RichText::new(text).color(ui.visuals().text_color().gamma_multiply(0.75))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_theme::tests::sample;

    #[test]
    fn every_text_is_readable_with_a_system_palette() {
        for (name, dark) in [("nord", true), ("latte", false)] {
            let visuals = palette_visuals(&sample(name));
            assert_eq!(visuals.dark_mode, dark);
            let widgets = &visuals.widgets;
            let selection = &visuals.selection;
            for (color, background) in [
                (visuals.text_color(), visuals.panel_fill),
                (visuals.error_fg_color, visuals.panel_fill),
                (visuals.warn_fg_color, visuals.panel_fill),
                (selection.stroke.color, selection.bg_fill),
                (widgets.inactive.text_color(), widgets.inactive.weak_bg_fill),
                (widgets.hovered.text_color(), widgets.hovered.weak_bg_fill),
            ] {
                let ratio = contrast(color, background);
                assert!(ratio >= 4.0, "{name}: {color:?} en {background:?}, {ratio}");
            }
        }
    }

    #[test]
    fn only_the_system_preference_uses_the_palette() {
        let ctx = egui::Context::default();
        let palette = sample("nord");
        let panel = |theme| ctx.style_of(theme).visuals.panel_fill;
        apply_colors(&ctx, ThemePreference::System, Some(&palette));
        assert_eq!(panel(egui::Theme::Dark), palette.base);
        assert_ne!(BoardColors::get(&ctx), BoardColors::default());
        apply_colors(&ctx, ThemePreference::Light, Some(&palette));
        assert_eq!(panel(egui::Theme::Light), Visuals::light().panel_fill);
        assert_eq!(BoardColors::get(&ctx), BoardColors::default());
    }
}
