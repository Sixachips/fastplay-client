//! The game screen: opponents strip, board chain, your hand, and the
//! play / pass / play-again controls.
//!
//! Interaction model: tap a playable tile to PICK it up — nothing is played on
//! that tap. While a tile is picked, a placement bar above the hand offers one
//! button per end it fits, and the two pips shown at the ends of the board are
//! tap targets for the same move. Tapping the picked tile again puts it back.
//! An empty board has no ends to choose between, so the opening tile gets a
//! single confirm button (the server ignores the side there).

use yew::prelude::*;

use crate::legality::{fit, has_playable, open_ends};
use crate::protocol::{
    team_name, team_of, ClientToServer, EndReason, GameResult, PublicGameState, PublicRoomState,
    PublicTile, Side, SEAT_COUNT,
};
use crate::session::SocketState;
use crate::state::{Msg, ToastKind};
use crate::view::board::BoardView;
use crate::view::domino::{Domino, DominoOrientation, DominoSize};
use crate::view::TopBar;
use crate::Api;

#[derive(Properties, PartialEq)]
pub struct Props {
    pub api: Api,
}

/// One legal landing spot for the picked tile: which end of the chain, the pip
/// it matches, and how the tile will read once it is down.
#[derive(Clone)]
struct Placement {
    side: Side,
    end_pip: u8,
    reads: String,
}

/// Landing spots for `tile`, in board order (left end first). Empty while the
/// board is empty: there is nothing to choose between before the opener.
fn placements(tile: PublicTile, game: &PublicGameState) -> Vec<Placement> {
    if game.board.is_empty() {
        return Vec::new();
    }
    let f = fit(tile, game);
    let mut spots = Vec::with_capacity(2);
    if let Some(pip) = game.left_end.filter(|_| f.left) {
        // On the left end the matching pip faces the chain, i.e. to its right.
        spots.push(Placement {
            side: Side::Left,
            end_pip: pip,
            reads: format!("{}|{}", tile.outer_pip_at(pip), pip),
        });
    }
    if let Some(pip) = game.right_end.filter(|_| f.right) {
        spots.push(Placement {
            side: Side::Right,
            end_pip: pip,
            reads: format!("{}|{}", pip, tile.outer_pip_at(pip)),
        });
    }
    spots
}

#[function_component(GameView)]
pub fn game_view(props: &Props) -> Html {
    let api = props.api.clone();
    let Some(room) = api.state.room.clone() else {
        return Html::default();
    };
    let Some(game) = api.state.game.clone() else {
        return Html::default();
    };
    let hand = api.state.hand.clone();
    let selected = use_state(|| Option::<PublicTile>::None);

    let you = room.you;
    let over = game.result.is_some();
    let my_turn = !over && game.turn == you;
    let playable_exists = has_playable(&hand, &game);
    let must_pass = my_turn && !playable_exists;

    // Any new snapshot invalidates a pending pick.
    {
        let selected = selected.clone();
        let key = (game.turn, game.board.len(), game.result);
        use_effect_with(key, move |_| {
            selected.set(None);
        });
    }

    // A pick only counts while we still hold the tile and it is our turn, so a
    // snapshot that ends our turn (or retires the tile) cannot leave a dangling
    // placement bar pointing at a tile that is already on the table.
    let picked = (*selected).filter(|tile| my_turn && hand.contains(tile));
    let spots = picked
        .map(|tile| placements(tile, &game))
        .unwrap_or_default();
    let fit_left = spots.iter().any(|spot| spot.side == Side::Left);
    let fit_right = spots.iter().any(|spot| spot.side == Side::Right);

    let on_tile = {
        let api = api.clone();
        let game = game.clone();
        let selected = selected.clone();
        Callback::from(move |tile: PublicTile| {
            if !my_turn {
                return;
            }
            if !fit(tile, &game).any() {
                // A silent no-op reads as a broken screen: name the pips the
                // tile failed to match, and say whether anything can go down.
                let text =
                    if let Some(required) = game.opening_tile.filter(|_| game.board.is_empty()) {
                        // The first hand of a session: only the 6|6 may open.
                        format!("Esta mano abre con {required} — elígela para empezar")
                    } else if playable_exists {
                        format!(
                            "{tile} no encaja en {} — prueba con otra ficha",
                            open_ends(&game)
                        )
                    } else {
                        format!(
                            "{tile} no encaja en {} — tienes que pasar",
                            open_ends(&game)
                        )
                    };
                api.state.dispatch(Msg::ShowToast {
                    kind: ToastKind::Warn,
                    text,
                });
                return;
            }
            // Tap to pick it up; tap the picked tile again to put it back.
            selected.set(if *selected == Some(tile) {
                None
            } else {
                Some(tile)
            });
        })
    };

    // Confirms the picked tile onto one end. The board ends fire the same
    // callback, so the bar is a shortcut, not the only way to place.
    let on_place = {
        let api = api.clone();
        let selected = selected.clone();
        Callback::from(move |side: Side| {
            if let Some(tile) = *selected {
                api.send_cmd(ClientToServer::PlayTile { tile, side });
                selected.set(None);
            }
        })
    };
    let on_cancel = {
        let selected = selected.clone();
        Callback::from(move |_: MouseEvent| selected.set(None))
    };

    let on_pass = {
        let api = api.clone();
        Callback::from(move |_: MouseEvent| api.send_cmd(ClientToServer::PassTurn))
    };
    let on_play_again = {
        let api = api.clone();
        Callback::from(move |_: MouseEvent| api.play_again())
    };
    let on_leave = {
        let api = api.clone();
        Callback::from(move |_: MouseEvent| api.leave())
    };

    let status = if over {
        if game.result.is_some_and(|result| result.is_closed()) {
            "Partida cerrada".to_owned()
        } else {
            "Partida terminada".to_owned()
        }
    } else if !my_turn {
        let name = api.state.name_at(game.turn).unwrap_or("Un jugador");
        format!("Juega {name}…")
    } else if picked.is_some() {
        "Elige el extremo".to_owned()
    } else if must_pass {
        "Nada encaja — pasa".to_owned()
    } else {
        "Tu turno — elige una ficha".to_owned()
    };

    let player_card = |seat: usize| -> Html {
        let occupant = room.seats.iter().find(|s| s.seat as usize == seat);
        let count = game.hand_counts.get(seat).copied().unwrap_or(0);
        let active = !over && game.turn == seat;
        // The partner sits in the middle; the other two players keep their
        // relative sides, just as they would around a physical table.
        let side = match (seat + 4 - you) % 4 {
            0 => "Tú",
            1 => "Derecha",
            2 => "Compañero",
            _ => "Izquierda",
        };
        let team = match seat {
            0 | 2 => "team-north-south",
            _ => "team-east-west",
        };
        let name = occupant
            .map(|o| o.name.clone())
            .unwrap_or_else(|| "—".to_owned());
        let seat_label = if occupant.is_some() {
            format!("{side}: {name}, {count} fichas")
        } else {
            format!("{side}: asiento vacío")
        };
        html! {
            <div
                class={classes!("player", team,
                    active.then_some("active"),
                    (seat == you).then_some("self"),
                    occupant.is_none().then_some("gone"))}
                role="group"
                aria-label={seat_label}
            >
                <span class="player-side">{side}</span>
                <span class="player-name">{name}</span>
                <span class="player-count">
                    if occupant.is_some() {
                        <span class="player-backs" aria-hidden="true">
                            { for (0..count).map(|_| html! { <span class="player-back" /> }) }
                        </span>
                        <span class="player-count-number">{count}</span>
                    } else {
                        {"✕"}
                    }
                </span>
            </div>
        }
    };

    let score_target = game.score.target;
    let score_width = move |points: u16| {
        if score_target == 0 {
            0.0
        } else {
            f64::from(points.min(score_target)) * 100.0 / f64::from(score_target)
        }
    };
    let score_bar = html! {
        <div
            class="match-score"
            aria-label={format!(
                "Norte–Sur {} puntos, Oeste–Este {} puntos; objetivo {}",
                game.score.points[0], game.score.points[1], game.score.target
            )}
        >
            <div class="match-team team-north-south">
                <div class="match-team-line">
                    <span class="match-team-name">{"Norte–Sur"}</span>
                    <strong>{game.score.points[0]}</strong>
                </div>
                <div class="score-track" aria-hidden="true">
                    <span class="score-fill" style={format!("width: {:.2}%", score_width(game.score.points[0]))} />
                </div>
            </div>
            <span class="match-target">{format!("a {}", game.score.target)}</span>
            <div class="match-team match-team-right team-east-west">
                <div class="match-team-line">
                    <strong>{game.score.points[1]}</strong>
                    <span class="match-team-name">{"Oeste–Este"}</span>
                </div>
                <div class="score-track" aria-hidden="true">
                    <span class="score-fill" style={format!("width: {:.2}%", score_width(game.score.points[1]))} />
                </div>
            </div>
        </div>
    };
    let seats = html! {
        <div class="table-seats">
            <div class="table-west">{ player_card((you + 3) % 4) }</div>
            <div class="table-north">{ player_card((you + 2) % 4) }</div>
            <div class="table-east">{ player_card((you + 1) % 4) }</div>
        </div>
    };
    let table = html! {
        <BoardView
            game={game.clone()}
            viewer={you}
            {fit_left}
            {fit_right}
            on_place={on_place.clone()}
        />
    };

    // Placement bar: shown while a tile is picked. It floats just above the
    // hand so opening it never resizes or shifts the felt.
    let place_bar = picked.map(|tile| {
        let open_table = {
            let on_place = on_place.clone();
            Callback::from(move |_: MouseEvent| on_place.emit(Side::Right))
        };
        html! {
            <div class="place-bar card">
                <div class="place-head">
                    <Domino tile={tile} size={DominoSize::Board} />
                    <span class="place-hint">{
                        if game.board.is_empty() {
                            match game.opening_tile {
                                Some(required) => {
                                    format!("Esta mano debe abrirse con {required}")
                                }
                                None => "Abre la mesa".to_owned(),
                            }
                        } else {
                            "Juégala en…".to_owned()
                        }
                    }</span>
                    <button class="btn btn-ghost place-cancel" onclick={on_cancel.clone()}>
                        {"Cancelar"}
                    </button>
                </div>
                <div class="place-row">
                    if game.board.is_empty() {
                        <button class="btn btn-primary" onclick={open_table}>
                            {"Abrir la mesa"}
                        </button>
                    } else {
                        { for spots.iter().map(|spot| {
                            let on_place = on_place.clone();
                            let side = spot.side;
                            let title = match side {
                                Side::Left => format!("Inicio · {}", spot.end_pip),
                                Side::Right => format!("Final · {}", spot.end_pip),
                            };
                            html! {
                                <button
                                    class="btn btn-primary place-end"
                                    data-end={match side { Side::Left => "left", Side::Right => "right" }}
                                    onclick={Callback::from(move |_: MouseEvent| on_place.emit(side))}
                                >
                                    <span class="place-end-pip">{ title }</span>
                                    <span class="place-end-reads">{ format!("se lee {}", spot.reads) }</span>
                                </button>
                            }
                        }) }
                    }
                </div>
            </div>
        }
    });

    let hand_name = api.state.name_at(you).unwrap_or("Tú").to_owned();
    let hand_row = html! {
        <div class="hand">
            <div class="hand-label">{format!("{hand_name} · Tu mano · {} fichas", hand.len())}</div>
            <div class="hand-row">
                { for hand.iter().map(|t| {
                    let tile = *t;
                    let playable = my_turn && fit(tile, &game).any();
                    let picked_tile = picked == Some(tile);
                    let on = {
                        let on_tile = on_tile.clone();
                        Callback::from(move |_: MouseEvent| on_tile.emit(tile))
                    };
                    let tile_label = if playable {
                        format!("{tile}, se puede jugar")
                    } else {
                        format!("{tile}, no encaja ahora")
                    };
                    html! {
                        <button
                            class={classes!("hand-tile",
                                playable.then_some("playable"),
                                (my_turn && !playable).then_some("unplayable"),
                                picked_tile.then_some("picked"))}
                            onclick={on}
                            aria-label={tile_label}
                            aria-pressed={picked_tile.to_string()}
                        >
                            <Domino
                                {tile}
                                size={DominoSize::Hand}
                                orientation={DominoOrientation::Vertical}
                            />
                        </button>
                    }
                }) }
            </div>
        </div>
    };

    // Closed-game reveal: when nobody could play, the server broadcasts every
    // seat's remaining tiles. Show them face-up, grouped per player, so the
    // pips that decided the blocked winner are visible to everyone.
    let reveal_panel =
        match (&game.result, api.state.reveal.as_ref()) {
            (Some(result), Some(hands)) if result.is_closed() && !hands.is_empty() => {
                let rows = hands.iter().map(|entry| {
                let seat = entry.seat as usize;
                let occupant = room.seats.iter().find(|s| s.seat as usize == seat);
                let pips: u32 = entry.hand.iter().map(|t| t.left as u32 + t.right as u32).sum();
                html! {
                    <div class="reveal-row">
                        <span class="reveal-name">
                            { occupant.map(|o| o.name.clone()).unwrap_or_else(|| "—".to_owned()) }
                        </span>
                        <span class="reveal-pips">{ format!("{pips} pintas") }</span>
                        <span class="reveal-tiles">
                            { for entry.hand.iter().map(|t| html! {
                                <Domino tile={*t} size={DominoSize::Board} />
                            }) }
                        </span>
                    </div>
                }
            });
                html! {
                    <div class="reveal card">
                        <div class="reveal-head">{"Todas las manos — la partida está cerrada"}</div>
                        { for rows }
                    </div>
                }
            }
            _ => Html::default(),
        };

    let actions = if let Some(result) = &game.result {
        let (title, subtitle) = result_text(result, &room, you);
        // Cumulative partnership score: the running total while the match is
        // alive, the clinching line once a partnership has crossed the target.
        let score_line = if game.score.over {
            let winner = game
                .score
                .winner_team
                .map(usize::from)
                .unwrap_or_else(|| usize::from(game.score.points[1] > game.score.points[0]));
            format!(
                "{} gana la partida {}–{} — toca \u{201c}Jugar otra vez\u{201d} para empezar una nueva",
                team_name(winner),
                game.score.points[0],
                game.score.points[1]
            )
        } else {
            format!(
                "{} {} – {} {} · primero en llegar a {}",
                team_name(0),
                game.score.points[0],
                game.score.points[1],
                team_name(1),
                game.score.target
            )
        };
        // Rematch readiness lives on the roster: tapping sends `PlayAgain`
        // and the server's echo marks this seat ready. The deal lands when
        // the whole table is ready — no socket cycling, no "seats taken".
        let i_am_ready = room.seats.iter().any(|s| s.seat as usize == you && s.ready);
        let ready_count = room.seats.iter().filter(|s| s.ready).count();
        let seats_here = room.seats.len();
        let hint = if seats_here < SEAT_COUNT {
            format!(
                "{seats_here} de {SEAT_COUNT} asientos ocupados — la siguiente partida se reparte \
                 cuando se llenen los asientos libres y todos toquen \u{201c}Jugar otra vez\u{201d}.",
            )
        } else if i_am_ready {
            format!(
                "{ready_count} de {seats_here} asientos listos — se reparte en cuanto la mesa esté completa.",
            )
        } else {
            format!(
                "Toca \u{201c}Jugar otra vez\u{201d} cuando estés listo — {ready_count} de \
                 {seats_here} asientos ya esperan.",
            )
        };
        html! {
            <div class="banner card">
                <h3>{ title }</h3>
                if let Some(subtitle) = subtitle { <p>{ subtitle }</p> }
                <p class={classes!("score-line", game.score.over.then_some("match-over"))}>{ score_line }</p>
                <p class="hint">{ hint }</p>
                <div class="banner-buttons">
                    if i_am_ready {
                        <button class="btn btn-primary" disabled={true}>{"Esperando a los jugadores…"}</button>
                    } else {
                        <button class="btn btn-primary" onclick={on_play_again}>{"Jugar otra vez"}</button>
                    }
                    <button class="btn btn-ghost" onclick={on_leave}>{"Salir"}</button>
                </div>
            </div>
        }
    } else {
        html! {
            <div class="actions">
                <button class="btn" disabled={!must_pass} onclick={on_pass}>{"Pasar"}</button>
                <button class="btn btn-ghost" onclick={on_leave.clone()}>{"Salir"}</button>
            </div>
        }
    };

    let offline = matches!(api.state.socket, SocketState::Reconnecting)
        .then(|| html! { <div class="offline-bar">{"Conexión perdida — reconectando…"}</div> });

    html! {
        <>
            <TopBar api={api.clone()} />
            { offline }
            <div class="page game">
                { score_bar }
                { seats }
                { table }
                <div class="hand-area">
                    { place_bar.unwrap_or_default() }
                    <div class="status-line" role="status" aria-live="polite">
                        <span class={classes!("status", my_turn.then_some("your-turn"))}>{status}</span>
                    </div>
                    { hand_row }
                </div>
                { reveal_panel }
                { actions }
            </div>
        </>
    }
}

/// Banner copy for each way a hand can end, told by partnership: the hand
/// belongs to a team, and the sentence names the points it banked.
fn result_text(
    result: &GameResult,
    room: &PublicRoomState,
    you: usize,
) -> (String, Option<String>) {
    let our_team = team_of(you);
    let scorer = result
        .out
        .and_then(|seat| room.seats.iter().find(|s| s.seat as usize == seat))
        .map(|s| s.name.clone());
    let banked = || {
        format!(
            "+{} punto{}",
            result.points,
            if result.points == 1 { "" } else { "s" }
        )
    };
    match (result.winner_team.map(usize::from), result.reason) {
        (Some(team), EndReason::HandEmpty) => (
            if team == our_team {
                "¡Tu pareja gana la mano! 🎉".to_owned()
            } else {
                format!(
                    "{} se queda sin fichas — gana la mano {}",
                    scorer.as_deref().unwrap_or("Un jugador"),
                    team_name(team)
                )
            },
            Some(format!(
                "se colocó la última ficha y las pintas de los rivales suman: {}",
                banked()
            )),
        ),
        (Some(team), EndReason::Blocked) => (
            if team == our_team {
                "Partida cerrada — ¡tu pareja gana por pintas! 🎉".to_owned()
            } else {
                format!("Partida cerrada — gana {} por pintas", team_name(team))
            },
            Some(format!("nadie pudo poner ficha · {}", banked())),
        ),
        (None, EndReason::Blocked) => (
            "Partida cerrada — empate".to_owned(),
            Some("las parejas empataron en pintas, así que nadie puntúa".to_owned()),
        ),
        (_, EndReason::Abandoned) => (
            "Partida anulada".to_owned(),
            Some("un jugador perdió la conexión · sin puntos".to_owned()),
        ),
        (None, EndReason::HandEmpty) => ("Partida terminada".to_owned(), None),
    }
}
