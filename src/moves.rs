//! Lista de jugadas con variantes y comentarios.

use eframe::egui::{Align, RichText, ScrollArea, Ui, vec2};

use crate::{
    game::{Game, NodeId, ROOT, Token},
    review::{Mark, Review, without_commands},
    theme::secondary,
};

const INDENT: f32 = 12.0;

#[derive(Default)]
pub struct MovesView {
    /// Jugada actual en el último cuadro, para desplazar la lista solo cuando cambia.
    shown: NodeId,
}

/// Trozo de la partida que se dibuja seguido, con la sangría de su variante.
struct Block<'a> {
    depth: usize,
    tokens: Vec<Token<'a>>,
}

impl MovesView {
    /// Dibuja la lista, con las marcas de la revisión, y devuelve la jugada en la que se ha
    /// hecho clic.
    pub fn show(&mut self, ui: &mut Ui, game: &Game, review: Option<&Review>) -> Option<NodeId> {
        let players = [game.header("White"), game.header("Black")];
        if players.iter().any(Option::is_some) {
            let [white, black] = players.map(|name| name.unwrap_or("?"));
            ui.label(RichText::new(format!("{white} – {black}")).strong());
        }

        let current = game.current();
        let scroll = std::mem::replace(&mut self.shown, current) != current;
        let mut clicked = None;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if scroll && current == ROOT {
                    ui.scroll_to_cursor(Some(Align::TOP));
                }
                for block in blocks(game) {
                    ui.horizontal_wrapped(|ui| {
                        let spacing = ui.spacing_mut();
                        spacing.item_spacing.x = 2.0;
                        spacing.button_padding = vec2(6.0, 2.0);
                        spacing.interact_size.y = 24.0;
                        ui.add_space(block.depth as f32 * INDENT);
                        // El número se repite al empezar y después de un comentario visible.
                        let mut numbered = true;
                        for token in block.tokens {
                            match token {
                                Token::Move { node, .. } => {
                                    let mark = review.and_then(|r| r.mark(node));
                                    let depth = block.depth;
                                    let (mut text, mark) =
                                        move_label(game, node, numbered, depth, mark);
                                    numbered = false;
                                    // Sobre el fondo de la jugada actual no se leería el color.
                                    if node == current {
                                        text = text.color(ui.visuals().selection.stroke.color);
                                    } else if let Some(mark) = mark {
                                        text = text.color(mark.color(ui.visuals().dark_mode));
                                    }
                                    let label = ui.selectable_label(node == current, text);
                                    if scroll && node == current {
                                        label.scroll_to_me(Some(Align::Center));
                                    }
                                    if label.clicked() {
                                        clicked = Some(node);
                                    }
                                }
                                Token::Comment(text) => {
                                    // Las órdenes como `[%eval 0.3]` son para programas.
                                    let text = without_commands(text, "%");
                                    if !text.is_empty() {
                                        ui.label(secondary(ui, text));
                                        numbered = true;
                                    }
                                }
                                Token::OpenVariation | Token::CloseVariation => {}
                            }
                        }
                    });
                }
            });
        clicked
    }
}

/// Texto de la jugada y su marca, sea de la revisión o ya anotada.
fn move_label(
    game: &Game,
    node: NodeId,
    numbered: bool,
    depth: usize,
    mark: Option<Mark>,
) -> (RichText, Option<Mark>) {
    let mut text = game.move_text(node, numbered);
    let nags = &game.node(node).nags;
    for nag in nags {
        text.push_str(nag_symbol(*nag));
    }
    let annotated = nags.iter().find_map(|&nag| Mark::from_nag(nag));
    if let (None, Some(mark)) = (annotated, mark) {
        text.push_str(mark.symbol());
    }
    let mut text = RichText::new(text);
    if depth == 0 {
        text = text.strong();
    }
    (text, mark.or(annotated))
}

/// Símbolos habituales; los demás NAG se conservan en el PGN pero no se muestran.
fn nag_symbol(nag: u8) -> &'static str {
    match nag {
        1 => "!",
        3 => "!!",
        5 => "!?",
        _ => Mark::from_nag(nag).map_or("", Mark::symbol),
    }
}

/// Agrupa la partida en bloques: cada variante empieza en su propia línea.
fn blocks(game: &Game) -> Vec<Block<'_>> {
    let mut depth = 0;
    let mut blocks: Vec<Block> = Vec::new();
    let mut split = true;
    for token in game.tokens() {
        match token {
            Token::OpenVariation => (depth, split) = (depth + 1, true),
            Token::CloseVariation => (depth, split) = (depth - 1, true),
            _ => {
                if split {
                    blocks.push(Block {
                        depth,
                        tokens: Vec::new(),
                    });
                    split = false;
                }
                if let Some(block) = blocks.last_mut() {
                    block.tokens.push(token);
                }
            }
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use crate::pgn;

    #[test]
    fn variations_are_indented_blocks() {
        let pgn = "1. e4 (1. d4 d5 (1... Nf6) 2. c4) (1. c4) 1... e5 *";
        let game = pgn::read_game(pgn.as_bytes(), 0).unwrap().game;
        let shape: Vec<_> = super::blocks(&game)
            .iter()
            .map(|b| (b.depth, b.tokens.len()))
            .collect();
        assert_eq!(shape, [(0, 1), (1, 2), (2, 1), (1, 1), (1, 1), (0, 1)]);
    }
}
