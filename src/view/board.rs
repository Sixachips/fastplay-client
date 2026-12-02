//! Square table renderer. New snapshots carry opening geometry and use the
//! coiling layout; legacy snapshots retain the linear, scrollable chain.

use yew::prelude::*;

use crate::chain_layout::{layout_chain, EndAnchor, LaidTile, TABLE_SIZE};
use crate::protocol::{PublicGameState, PublicTile, Side};
use crate::view::domino::{Domino, DominoOrientation, DominoSize};

#[derive(Properties, PartialEq)]
pub struct Props {
    pub game: PublicGameState,
    pub viewer: usize,
    pub fit_left: bool,
    pub fit_right: bool,
    pub on_place: Callback<Side>,
}

fn percentage(value: i32) -> f64 {
    f64::from(value) * 100.0 / f64::from(TABLE_SIZE)
}

fn anchor_style(anchor: EndAnchor) -> String {
    format!(
        "left: {:.4}%; top: {:.4}%",
        percentage(anchor.x),
        percentage(anchor.y)
    )
}

fn slot_style(tile: &LaidTile) -> String {
    format!(
        "left: {:.4}%; top: {:.4}%; width: {:.4}%; height: {:.4}%",
        percentage(tile.x),
        percentage(tile.y),
        percentage(tile.width()),
        percentage(tile.height())
    )
}

fn end_button(
    side: Side,
    pip: Option<u8>,
    fits: bool,
    anchor: Option<EndAnchor>,
    on_place: Callback<Side>,
) -> Html {
    let label = pip
        .map(|pip| pip.to_string())
        .unwrap_or_else(|| "–".to_owned());
    let title = match (side, pip) {
        (Side::Left, Some(pip)) => format!("Jugar en el inicio de la cadena ({pip})"),
        (Side::Right, Some(pip)) => format!("Jugar en el final de la cadena ({pip})"),
        _ => "Extremo de la cadena".to_owned(),
    };
    let style = anchor.map(anchor_style).unwrap_or_default();
    let side_class = match side {
        Side::Left => "end-left",
        Side::Right => "end-right",
    };
    html! {
        <button
            class={classes!(
                "end",
                "end-btn",
                side_class,
                anchor.is_some().then_some("board-end"),
                fits.then_some("fit")
            )}
            data-end={match side { Side::Left => "left", Side::Right => "right" }}
            {style}
            title={title.clone()}
            disabled={!fits}
            onclick={Callback::from(move |_: MouseEvent| on_place.emit(side))}
            aria-label={title.clone()}
        >
            { label }
        </button>
    }
}

/// The single tile added at either logical end. Anything larger is a redeal or
/// a missed snapshot, not a move we can animate confidently.
fn added_index(previous: &[PublicTile], next: &[PublicTile]) -> Option<usize> {
    if next.len() != previous.len() + 1 {
        return None;
    }
    if next[1..] == *previous {
        Some(0)
    } else if next[..next.len() - 1] == *previous {
        Some(next.len() - 1)
    } else {
        None
    }
}

#[function_component(BoardView)]
pub fn board_view(props: &Props) -> Html {
    let game = &props.game;
    let previous_board = use_mut_ref(Vec::<PublicTile>::new);
    let just_played = added_index(&previous_board.borrow(), &game.board);
    {
        let previous_board = previous_board.clone();
        use_effect_with(game.board.clone(), move |board| {
            *previous_board.borrow_mut() = board.clone();
            || ()
        });
    }

    let layout = game
        .opening_index
        .and_then(|opening| layout_chain(&game.board, opening, game.opener, props.viewer));
    let on_place = props.on_place.clone();

    if game.board.is_empty() {
        return html! {
            <div class="table-board">
                <div class="table-square table-square-empty">
                    <div class="chain chain-canvas">
                        <div class="chain-empty">{"La mesa está vacía — la primera ficha abre."}</div>
                    </div>
                </div>
            </div>
        };
    }

    if let Some(layout) = layout {
        let tiles = layout.tiles.iter().map(|laid| {
            let stored = game.board[laid.index];
            let tile = if laid.reversed {
                PublicTile {
                    left: stored.right,
                    right: stored.left,
                }
            } else {
                stored
            };
            let orientation = if laid.vertical {
                DominoOrientation::Vertical
            } else {
                DominoOrientation::Horizontal
            };
            let key = format!("{}-{}", stored.normalized().left, stored.normalized().right);
            html! {
                <div
                    class="chain-slot"
                    {key}
                    style={slot_style(laid)}
                    data-index={laid.index.to_string()}
                    data-direction={laid.direction.as_str()}
                    data-opening={laid.is_opening().then_some("true")}
                >
                    <Domino
                        {tile}
                        size={DominoSize::Board}
                        {orientation}
                        crosswise={laid.crosswise}
                        highlight={just_played == Some(laid.index)}
                    />
                </div>
            }
        });
        html! {
            <div class="table-board">
                <div class="table-square">
                    <div class="chain chain-canvas">
                        { for tiles }
                    </div>
                </div>
                { end_button(Side::Left, game.left_end, props.fit_left, Some(layout.left_end), on_place.clone()) }
                { end_button(Side::Right, game.right_end, props.fit_right, Some(layout.right_end), on_place) }
            </div>
        }
    } else {
        // Compatibility with a server that does not yet publish opening_index.
        // Its snapshots cannot safely identify the centre after a reconnect.
        let tiles = game.board.iter().map(|tile| {
            let double = tile.is_double();
            html! {
                <Domino
                    tile={*tile}
                    size={DominoSize::Board}
                    orientation={if double { DominoOrientation::Vertical } else { DominoOrientation::Horizontal }}
                    crosswise={double}
                />
            }
        });
        html! {
            <div class="table-board table-board-legacy">
                <div class="table-square legacy-square">
                    <div class="ends">
                        { end_button(Side::Left, game.left_end, props.fit_left, None, on_place.clone()) }
                        { end_button(Side::Right, game.right_end, props.fit_right, None, on_place) }
                    </div>
                    <div class="chain chain-linear">
                        { for tiles }
                    </div>
                </div>
            </div>
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(left: u8, right: u8) -> PublicTile {
        PublicTile { left, right }
    }

    #[test]
    fn only_a_single_end_addition_is_animated() {
        let (a, b, c) = (tile(1, 2), tile(2, 3), tile(3, 4));
        assert_eq!(added_index(&[a, b], &[a, b, c]), Some(2));
        assert_eq!(added_index(&[a, b], &[c, a, b]), Some(0));
        assert_eq!(added_index(&[a], &[a, b, c]), None);
        assert_eq!(added_index(&[a, b], &[a, c, b]), None);
        assert_eq!(added_index(&[a, b], &[a, b]), None);
    }
}
