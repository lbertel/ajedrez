//! Figuras de las piezas: SVG incluidos en el binario, dibujados al tamaño exacto de la
//! casilla para que se vean nítidos.

use eframe::egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, emath::GuiRounding,
    pos2,
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Resolvers, Tree},
};
use shakmaty::{Piece, Role};

macro_rules! svg {
    ($name:literal) => {
        include_bytes!(concat!("../assets/pieces/", $name, ".svg"))
    };
}

/// Parte de la casilla que ocupa la figura; deja sitio a las coordenadas.
const SCALE: f32 = 0.92;

/// En el orden de `index`.
const SVGS: [&[u8]; 12] = [
    svg!("wP"),
    svg!("wN"),
    svg!("wB"),
    svg!("wR"),
    svg!("wQ"),
    svg!("wK"),
    svg!("bP"),
    svg!("bN"),
    svg!("bB"),
    svg!("bR"),
    svg!("bQ"),
    svg!("bK"),
];

fn index(piece: Piece) -> usize {
    let role = match piece.role {
        Role::Pawn => 0,
        Role::Knight => 1,
        Role::Bishop => 2,
        Role::Rook => 3,
        Role::Queen => 4,
        Role::King => 5,
    };
    piece.color.fold_wb(role, role + 6)
}

#[derive(Default)]
pub struct Pieces {
    /// Lado de las texturas, en píxeles.
    size: u32,
    textures: Vec<TextureHandle>,
}

impl Pieces {
    /// Prepara las texturas para casillas de `side` puntos.
    pub fn prepare(&mut self, ctx: &Context, side: f32) {
        let size = (side * SCALE * ctx.pixels_per_point()).round().max(1.0) as u32;
        if size == self.size {
            return;
        }
        self.size = size;
        self.textures = SVGS
            .iter()
            .map(|svg| ctx.load_texture("piece", render(svg, size), TextureOptions::LINEAR))
            .collect();
    }

    pub fn paint(&self, painter: &Painter, rect: Rect, piece: Piece) {
        if let Some(texture) = self.textures.get(index(piece)) {
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let rect = Rect::from_center_size(rect.center(), rect.size() * SCALE);
            let rect = rect.round_to_pixels(painter.pixels_per_point());
            painter.image(texture.id(), rect, uv, Color32::WHITE);
        }
    }
}

fn render(svg: &[u8], size: u32) -> ColorImage {
    let tree = Tree::from_data(svg, &Options::default(), &Resolvers::default())
        .expect("SVG incluido válido");
    let mut pixmap = Pixmap::new(size, size).expect("tamaño mayor que cero");
    let scale = size as f32 / tree.size().width();
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    ColorImage::from_rgba_premultiplied([size as usize; 2], pixmap.data())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_renders() {
        for svg in SVGS {
            let image = render(svg, 60);
            let opaque = image.pixels().iter().filter(|p| p.a() == 255).count();
            assert!(opaque > 300 && image.pixels()[0].a() == 0, "{opaque}");
        }
    }
}
