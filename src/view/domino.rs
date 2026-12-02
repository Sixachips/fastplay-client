//! A domino drawn as two pip squares, pure CSS (3×3 dot grids).
//!
//! Board tiles can run in any direction. Their pips rotate with the tile face,
//! while `crosswise` remains a semantic marker for doubles across the chain.

use yew::prelude::*;

use crate::protocol::PublicTile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DominoSize {
    /// A larger, upright tile in the player's hand.
    Hand,
    /// A tile on the table or in a placement preview.
    Board,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DominoOrientation {
    Horizontal,
    Vertical,
}

#[derive(Properties, PartialEq)]
pub struct Props {
    pub tile: PublicTile,
    #[prop_or(DominoSize::Board)]
    pub size: DominoSize,
    #[prop_or(DominoOrientation::Horizontal)]
    pub orientation: DominoOrientation,
    /// Whether this double lies across the chain. Orientation is separate:
    /// doubles are upright on a horizontal run and flat on a vertical one.
    #[prop_or(false)]
    pub crosswise: bool,
    #[prop_or(false)]
    pub highlight: bool,
    #[prop_or_default]
    pub classes: Classes,
}

/// Pip layout on a 3×3 grid, cell indices 1..=9 (row-major).
fn pattern(pips: u8) -> &'static [u8] {
    match pips {
        0 => &[],
        1 => &[5],
        2 => &[1, 9],
        3 => &[1, 5, 9],
        4 => &[1, 3, 7, 9],
        5 => &[1, 3, 5, 7, 9],
        6 => &[1, 3, 4, 6, 7, 9],
        _ => &[],
    }
}

/// Rotate a pattern clockwise. A horizontal six therefore reads as three
/// columns by two rows, rather than keeping the upright tile's pip geometry.
fn face_pattern(pips: u8, rotated: bool) -> Vec<u8> {
    let cells = pattern(pips);
    if !rotated {
        return cells.to_vec();
    }
    let mut rotated: Vec<_> = cells
        .iter()
        .map(|cell| {
            let index = cell - 1;
            let row = index / 3;
            let column = index % 3;
            column * 3 + (2 - row) + 1
        })
        .collect();
    rotated.sort_unstable();
    rotated
}

fn half(pips: u8, orientation: DominoOrientation) -> Html {
    let dots = face_pattern(pips, orientation == DominoOrientation::Horizontal);
    html! {
        <div class="domino-half">
            { for (1..=9).map(|cell| html! {
                <span class={classes!("pip-cell", dots.contains(&cell).then_some("pip-on"))} />
            }) }
        </div>
    }
}

#[function_component(Domino)]
pub fn domino(props: &Props) -> Html {
    let size_class = match props.size {
        DominoSize::Hand => "domino-hand",
        DominoSize::Board => "domino-board",
    };
    let orientation_class = match props.orientation {
        DominoOrientation::Horizontal => "domino-horizontal",
        DominoOrientation::Vertical => "domino-vertical",
    };
    html! {
        <div
            class={classes!(
                "domino",
                size_class,
                orientation_class,
                props.crosswise.then_some("domino-cross"),
                props.highlight.then_some("domino-highlight"),
                props.classes.clone()
            )}
            role="img"
            aria-label={props.tile.to_string()}
        >
            { half(props.tile.left, props.orientation) }
            <div class="domino-sep" />
            { half(props.tile.right, props.orientation) }
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_pips_turn_with_the_tile_face() {
        assert_eq!(face_pattern(6, true), [1, 2, 3, 7, 8, 9]);
        assert_eq!(face_pattern(2, true), [3, 7]);
        assert_eq!(face_pattern(6, false), [1, 3, 4, 6, 7, 9]);
    }
}
