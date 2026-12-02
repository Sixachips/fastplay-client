//! Pure geometry for the domino chain on a square table.
//!
//! The server keeps the chain in logical left-to-right order. Inspired by the
//! physical-table layout in https://github.com/kikomatos20/domino, this module
//! centres the opener, walks both arms outwards, and turns corners at the felt
//! edge. Coordinates use a fixed virtual canvas; the view converts them to
//! percentages so every tile scales together.

use crate::protocol::PublicTile;

pub const TABLE_SIZE: i32 = 580;
pub const TILE_LONG: i32 = 56;
pub const TILE_SHORT: i32 = 28;
const MARGIN: i32 = 6;
const TURN_INSET: i32 = TILE_LONG;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Right,
    Down,
    Left,
    Up,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Right => "right",
            Self::Down => "down",
            Self::Left => "left",
            Self::Up => "up",
        }
    }

    fn vector(self) -> (i32, i32) {
        match self {
            Self::Right => (1, 0),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Up => (0, -1),
        }
    }

    fn clockwise(self) -> Self {
        match self {
            Self::Right => Self::Down,
            Self::Down => Self::Left,
            Self::Left => Self::Up,
            Self::Up => Self::Right,
        }
    }

    fn counter_clockwise(self) -> Self {
        match self {
            Self::Right => Self::Up,
            Self::Down => Self::Right,
            Self::Left => Self::Down,
            Self::Up => Self::Left,
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Up => Self::Down,
        }
    }

    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arm {
    Opening,
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaidTile {
    pub index: usize,
    pub x: i32,
    pub y: i32,
    pub direction: Direction,
    pub vertical: bool,
    pub reversed: bool,
    pub crosswise: bool,
    arm: Arm,
}

impl LaidTile {
    pub fn width(self) -> i32 {
        if self.vertical {
            TILE_SHORT
        } else {
            TILE_LONG
        }
    }

    pub fn height(self) -> i32 {
        if self.vertical {
            TILE_LONG
        } else {
            TILE_SHORT
        }
    }

    pub fn is_opening(self) -> bool {
        self.arm == Arm::Opening
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndAnchor {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainLayout {
    /// Tiles in the server's logical board order, not drawing order.
    pub tiles: Vec<LaidTile>,
    pub left_end: EndAnchor,
    pub right_end: EndAnchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Rect {
    fn right(self) -> i32 {
        self.x + self.w
    }

    fn bottom(self) -> i32 {
        self.y + self.h
    }
}

/// (length along the chain, width across it). A double is always crosswise.
fn extents(double: bool) -> (i32, i32) {
    if double {
        (TILE_SHORT, TILE_LONG)
    } else {
        (TILE_LONG, TILE_SHORT)
    }
}

/// Place a tile whose trailing edge sits at `cursor`, travelling in `dir`.
fn rect_for(cursor: (i32, i32), dir: Direction, double: bool) -> Rect {
    let (along, across) = extents(double);
    let (cx, cy) = cursor;
    match dir {
        Direction::Right => Rect {
            x: cx,
            y: cy - across / 2,
            w: along,
            h: across,
        },
        Direction::Down => Rect {
            x: cx - across / 2,
            y: cy,
            w: across,
            h: along,
        },
        Direction::Left => Rect {
            x: cx - along,
            y: cy - across / 2,
            w: along,
            h: across,
        },
        Direction::Up => Rect {
            x: cx - across / 2,
            y: cy - along,
            w: across,
            h: along,
        },
    }
}

fn collides(rect: Rect, placed: &[Rect]) -> bool {
    placed.iter().any(|other| {
        rect.x < other.right()
            && other.x < rect.right()
            && rect.y < other.bottom()
            && other.y < rect.bottom()
    })
}

fn exceeds(rect: Rect, dir: Direction) -> bool {
    match dir {
        Direction::Right => rect.right() > TABLE_SIZE - MARGIN - TURN_INSET,
        Direction::Down => rect.bottom() > TABLE_SIZE - MARGIN - TURN_INSET,
        Direction::Left => rect.x < MARGIN + TURN_INSET,
        Direction::Up => rect.y < MARGIN + TURN_INSET,
    }
}

fn inside_felt(rect: Rect) -> bool {
    rect.x >= 0 && rect.y >= 0 && rect.right() <= TABLE_SIZE && rect.bottom() <= TABLE_SIZE
}

/// Move the cursor around a corner. Mixed tiles tuck into the corner square;
/// a crosswise double can sit squarely beyond the previous tile's face.
fn corner_cursor(
    cursor: (i32, i32),
    from: Direction,
    to: Direction,
    previous_across: i32,
    double: bool,
) -> (i32, i32) {
    let (along, across) = extents(double);
    let (fx, fy) = from.vector();
    let (tx, ty) = to.vector();
    if double {
        (
            cursor.0 + fx * (across / 2) - tx * (along / 2),
            cursor.1 + fy * (across / 2) - ty * (along / 2),
        )
    } else {
        (
            cursor.0 - fx * (across / 2) + tx * (previous_across / 2),
            cursor.1 - fy * (across / 2) + ty * (previous_across / 2),
        )
    }
}

#[derive(Debug, Clone, Copy)]
struct WalkStep {
    next_cursor: (i32, i32),
    direction: Direction,
    rect: Rect,
}

fn step_in_direction(
    cursor: (i32, i32),
    from: Direction,
    to: Direction,
    previous_across: i32,
    tile: PublicTile,
) -> WalkStep {
    let double = tile.is_double();
    let (along, _) = extents(double);
    let corner = if from == to {
        cursor
    } else {
        corner_cursor(cursor, from, to, previous_across, double)
    };
    let (dx, dy) = to.vector();
    WalkStep {
        next_cursor: (corner.0 + dx * along, corner.1 + dy * along),
        direction: to,
        rect: rect_for(corner, to, double),
    }
}

struct Walker<'a> {
    forward: bool,
    placed: &'a mut Vec<Rect>,
    output: &'a mut Vec<LaidTile>,
    attempts: usize,
}

impl Walker<'_> {
    fn walk(
        &mut self,
        tiles: &[(usize, PublicTile)],
        cursor: (i32, i32),
        direction: Direction,
        previous_across: i32,
    ) -> bool {
        let Some((&(index, tile), remaining)) = tiles.split_first() else {
            return true;
        };
        let straight = step_in_direction(cursor, direction, direction, previous_across, tile);
        let clockwise = step_in_direction(
            cursor,
            direction,
            direction.clockwise(),
            previous_across,
            tile,
        );
        let counter_clockwise = step_in_direction(
            cursor,
            direction,
            direction.counter_clockwise(),
            previous_across,
            tile,
        );
        let clear = |step: &WalkStep| inside_felt(step.rect) && !collides(step.rect, self.placed);

        // Straight is the natural choice, then the two joins around a corner.
        // Keeping all three candidates lets a later collision backtrack to an
        // earlier corner instead of drawing over the other arm. A straight tile
        // close to the border is a final fallback after both corner choices.
        let preferred_straight = clear(&straight) && !exceeds(straight.rect, direction);
        let emergency_straight = clear(&straight) && exceeds(straight.rect, direction);
        let candidates = [
            (straight, preferred_straight),
            (clockwise, clear(&clockwise)),
            (counter_clockwise, clear(&counter_clockwise)),
            (straight, emergency_straight),
        ];
        let (_, across) = extents(tile.is_double());
        for (step, allowed) in candidates {
            if !allowed || self.attempts == 0 {
                continue;
            }
            self.attempts -= 1;
            self.placed.push(step.rect);
            let vertical = if step.direction.is_horizontal() {
                tile.is_double()
            } else {
                !tile.is_double()
            };
            let reversed = if self.forward {
                matches!(step.direction, Direction::Left | Direction::Up)
            } else {
                matches!(step.direction, Direction::Right | Direction::Down)
            };
            self.output.push(LaidTile {
                index,
                x: step.rect.x,
                y: step.rect.y,
                direction: step.direction,
                vertical,
                reversed,
                crosswise: tile.is_double(),
                arm: if self.forward {
                    Arm::Forward
                } else {
                    Arm::Backward
                },
            });
            if self.walk(remaining, step.next_cursor, step.direction, across) {
                return true;
            }
            self.output.pop();
            self.placed.pop();
        }
        false
    }
}

fn end_anchor(tiles: &[LaidTile], index: usize, right_end: bool) -> Option<EndAnchor> {
    let item = tiles.iter().find(|item| item.index == index).copied()?;
    // The opening stores the forward direction. Every other tile stores the
    // direction in which its own arm was walked, already pointing outwards.
    let direction = if item.arm == Arm::Opening && !right_end {
        item.direction.opposite()
    } else {
        item.direction
    };
    let (dx, dy) = direction.vector();
    let along_screen = if direction.is_horizontal() {
        item.width()
    } else {
        item.height()
    };
    let reach = along_screen / 2 + TILE_SHORT;
    Some(EndAnchor {
        x: item.x + item.width() / 2 + dx * reach,
        y: item.y + item.height() / 2 + dy * reach,
    })
}

/// Lay out a nonempty chain. `None` means the snapshot does not contain enough
/// valid metadata to locate the opener; the view can then use its linear
/// compatibility renderer rather than inventing a centre.
pub fn layout_chain(
    board: &[PublicTile],
    opening_index: usize,
    opener: usize,
    viewer: usize,
) -> Option<ChainLayout> {
    if board.is_empty() || opening_index >= board.len() || opener >= 4 || viewer >= 4 {
        return None;
    }

    let opening = board[opening_index];
    let relative_opener = (opener + 4 - viewer) % 4;
    let opening_vertical = matches!(relative_opener, 1 | 3);
    let opening_width = if opening_vertical {
        TILE_SHORT
    } else {
        TILE_LONG
    };
    let opening_height = if opening_vertical {
        TILE_LONG
    } else {
        TILE_SHORT
    };
    let centre = TABLE_SIZE / 2;
    let opening_rect = Rect {
        x: centre - opening_width / 2,
        y: centre - opening_height / 2,
        w: opening_width,
        h: opening_height,
    };
    // The chain is perpendicular to the tile facing its opener.
    let forward_direction = if opening_vertical {
        Direction::Right
    } else {
        Direction::Down
    };
    let backward_direction = forward_direction.opposite();
    let mut tiles = vec![LaidTile {
        index: opening_index,
        x: opening_rect.x,
        y: opening_rect.y,
        direction: forward_direction,
        vertical: opening_vertical,
        reversed: false,
        crosswise: opening.is_double(),
        arm: Arm::Opening,
    }];
    let mut placed = vec![opening_rect];

    // Mixed openers have a separate lane for each half. A double has identical
    // halves, so both arms leave from its middle.
    let half_offset = if opening.is_double() {
        0
    } else {
        TILE_LONG / 4
    };
    let outward = TILE_SHORT / 2;
    let (forward_start, backward_start) = if forward_direction.is_horizontal() {
        (
            (centre + outward, centre + half_offset),
            (centre - outward, centre - half_offset),
        )
    } else {
        (
            (centre + half_offset, centre + outward),
            (centre - half_offset, centre - outward),
        )
    };

    let forward: Vec<_> = board
        .iter()
        .copied()
        .enumerate()
        .skip(opening_index + 1)
        .collect();
    let backward: Vec<_> = board[..opening_index]
        .iter()
        .copied()
        .enumerate()
        .rev()
        .collect();
    let forward_laid = {
        let mut walker = Walker {
            forward: true,
            placed: &mut placed,
            output: &mut tiles,
            attempts: 100_000,
        };
        walker.walk(&forward, forward_start, forward_direction, TILE_SHORT)
    };
    if !forward_laid {
        return None;
    }
    let backward_laid = {
        let mut walker = Walker {
            forward: false,
            placed: &mut placed,
            output: &mut tiles,
            attempts: 100_000,
        };
        walker.walk(&backward, backward_start, backward_direction, TILE_SHORT)
    };
    if !backward_laid {
        return None;
    }
    tiles.sort_by_key(|tile| tile.index);

    let left_end = end_anchor(&tiles, 0, false)?;
    let right_end = end_anchor(&tiles, board.len() - 1, true)?;
    Some(ChainLayout {
        tiles,
        left_end,
        right_end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(left: u8, right: u8) -> PublicTile {
        PublicTile { left, right }
    }

    fn layout(board: &[PublicTile], opening: usize) -> ChainLayout {
        layout_chain(board, opening, 0, 0).expect("valid opening geometry")
    }

    fn rect(item: &LaidTile) -> (i32, i32, i32, i32) {
        (
            item.x,
            item.y,
            item.x + item.width(),
            item.y + item.height(),
        )
    }

    fn assert_inside(item: &LaidTile) {
        let (left, top, right, bottom) = rect(item);
        assert!(
            left >= 0 && top >= 0,
            "tile {} escaped at {left},{top}",
            item.index
        );
        assert!(
            right <= TABLE_SIZE && bottom <= TABLE_SIZE,
            "tile {} escaped at {right},{bottom}",
            item.index
        );
    }

    fn overlap_area(a: &LaidTile, b: &LaidTile) -> i32 {
        let (al, at, ar, ab) = rect(a);
        let (bl, bt, br, bb) = rect(b);
        (ar.min(br) - al.max(bl)).max(0) * (ab.min(bb) - at.max(bt)).max(0)
    }

    fn assert_no_overlaps(chain: &ChainLayout) {
        for (position, a) in chain.tiles.iter().enumerate() {
            for b in &chain.tiles[position + 1..] {
                assert_eq!(
                    overlap_area(a, b),
                    0,
                    "tiles {} and {} overlap: {a:?} / {b:?}",
                    a.index,
                    b.index
                );
            }
        }
    }

    fn touches(a: &LaidTile, b: &LaidTile) -> bool {
        let (al, at, ar, ab) = rect(a);
        let (bl, bt, br, bb) = rect(b);
        let vertical_contact = (ar == bl || br == al) && ab.min(bb) > at.max(bt);
        let horizontal_contact = (ab == bt || bb == at) && ar.min(br) > al.max(bl);
        vertical_contact || horizontal_contact
    }

    /// Build a valid 28-tile chain. Hierholzer's walk consumes all 21 mixed
    /// tiles; each double is then inserted at a visit to its matching pip.
    fn full_chain(start: u8) -> Vec<PublicTile> {
        let mut edges = Vec::new();
        let mut adjacency = vec![Vec::new(); 7];
        for a in 0..=6u8 {
            for b in a + 1..=6 {
                let id = edges.len();
                edges.push((a, b));
                adjacency[a as usize].push((b, id));
                adjacency[b as usize].push((a, id));
            }
        }
        let mut used = vec![false; edges.len()];
        let mut stack = vec![start];
        let mut circuit = Vec::new();
        while let Some(&vertex) = stack.last() {
            let next = adjacency[vertex as usize]
                .iter()
                .find(|(_, id)| !used[*id])
                .copied();
            if let Some((other, id)) = next {
                used[id] = true;
                stack.push(other);
            } else {
                circuit.push(stack.pop().expect("a vertex"));
            }
        }
        circuit.reverse();
        assert_eq!(circuit.len(), 22);

        let mut doubled = [false; 7];
        let mut chain = Vec::new();
        for pair in circuit.windows(2) {
            let current = pair[0];
            if !doubled[current as usize] {
                chain.push(tile(current, current));
                doubled[current as usize] = true;
            }
            chain.push(tile(current, pair[1]));
        }
        let last = *circuit.last().expect("a circuit");
        if !doubled[last as usize] {
            chain.push(tile(last, last));
        }
        assert_eq!(chain.len(), 28);
        for pair in chain.windows(2) {
            assert_eq!(pair[0].right, pair[1].left, "invalid generated chain");
        }
        chain
    }

    #[test]
    fn opening_is_centered_and_faces_its_player() {
        let board = [tile(6, 6)];
        for viewer in 0..4 {
            for opener in 0..4 {
                let chain = layout_chain(&board, 0, opener, viewer).expect("one tile");
                let opening = chain.tiles[0];
                let relative = (opener + 4 - viewer) % 4;
                let expected_vertical = relative == 1 || relative == 3;
                assert_eq!(
                    opening.vertical, expected_vertical,
                    "viewer {viewer}, opener {opener}"
                );
                assert_eq!(
                    opening.x + opening.width() / 2,
                    TABLE_SIZE / 2,
                    "horizontal centre"
                );
                assert_eq!(
                    opening.y + opening.height() / 2,
                    TABLE_SIZE / 2,
                    "vertical centre"
                );
                assert_eq!(
                    opening.direction,
                    if expected_vertical {
                        Direction::Right
                    } else {
                        Direction::Down
                    },
                    "the chain runs crosswise to the opening tile"
                );
            }
        }
    }

    #[test]
    fn mixed_opener_sends_each_arm_out_of_its_matching_half() {
        // Logical order: 3|2 — 2|4 (opener) — 4|6.
        let board = [tile(3, 2), tile(2, 4), tile(4, 6)];
        let chain = layout(&board, 1);
        assert_eq!(
            chain.tiles.iter().map(|t| t.index).collect::<Vec<_>>(),
            [0, 1, 2]
        );

        let left = chain.tiles[0];
        let opening = chain.tiles[1];
        let right = chain.tiles[2];
        assert_eq!(
            (left.direction, right.direction),
            (Direction::Up, Direction::Down)
        );
        assert_eq!(left.x + left.width() / 2, opening.x + TILE_SHORT / 2);
        assert_eq!(
            right.x + right.width() / 2,
            opening.x + TILE_LONG - TILE_SHORT / 2
        );
        assert_eq!(left.y + left.height(), opening.y);
        assert_eq!(right.y, opening.y + opening.height());
        assert!(touches(&left, &opening));
        assert!(touches(&opening, &right));
    }

    #[test]
    fn adding_to_an_arm_does_not_move_that_arms_existing_tiles() {
        let opening = tile(6, 6);
        let first = layout(&[opening, tile(6, 5)], 0);
        let second = layout(&[opening, tile(6, 5), tile(5, 4), tile(4, 4)], 0);
        for old in first
            .tiles
            .iter()
            .filter(|tile| tile.index != 0 || first.tiles.len() == 1)
        {
            let new = second
                .tiles
                .iter()
                .find(|tile| tile.index == old.index)
                .expect("old tile");
            assert_eq!((old.x, old.y, old.direction), (new.x, new.y, new.direction));
        }

        let first = layout(&[tile(5, 6), opening], 1);
        let second = layout(&[tile(4, 4), tile(4, 5), tile(5, 6), opening], 3);
        let old = first.tiles[0];
        let new = second
            .tiles
            .iter()
            .find(|tile| tile.index == 2)
            .expect("old left tile");
        assert_eq!((old.x, old.y, old.direction), (new.x, new.y, new.direction));
    }

    #[test]
    fn doubles_are_crosswise_to_every_direction_of_travel() {
        let board = full_chain(0);
        for opening in [0, 7, 15, 27] {
            let chain = layout(&board, opening);
            for item in &chain.tiles {
                let double = board[item.index].is_double();
                assert_eq!(item.crosswise, double);
                if double || !item.is_opening() {
                    let expected = if double {
                        item.direction.is_horizontal()
                    } else {
                        !item.direction.is_horizontal()
                    };
                    assert_eq!(item.vertical, expected, "tile {}: {item:?}", item.index);
                }
            }
        }
    }

    #[test]
    fn full_chains_stay_on_the_felt_without_overlap_from_every_seat() {
        for start in 0..7 {
            let board = full_chain(start);
            for opening in [0, 5, 13, 27] {
                for viewer in 0..4 {
                    let chain = layout_chain(&board, opening, start as usize % 4, viewer)
                        .expect("full chain geometry");
                    assert_eq!(chain.tiles.len(), 28);
                    for item in &chain.tiles {
                        assert_inside(item);
                    }
                    assert_no_overlaps(&chain);
                    for pair in chain.tiles.windows(2) {
                        assert!(
                            touches(&pair[0], &pair[1]),
                            "start {start}, opening {opening}, viewer {viewer}: tiles {} and {} do not touch",
                            pair[0].index,
                            pair[1].index
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn anchors_stay_beyond_the_two_logical_ends() {
        let board = full_chain(3);
        let chain = layout(&board, 11);
        let left = chain.tiles.first().expect("left tile");
        let right = chain.tiles.last().expect("right tile");
        let anchor_inside = |anchor: EndAnchor, item: LaidTile| {
            let (left, top, right, bottom) = rect(&item);
            anchor.x >= left && anchor.x < right && anchor.y >= top && anchor.y < bottom
        };
        assert!(!anchor_inside(chain.left_end, *left));
        assert!(!anchor_inside(chain.right_end, *right));
    }

    #[test]
    fn invalid_geometry_is_rejected_instead_of_panicking() {
        assert!(layout_chain(&[], 0, 0, 0).is_none());
        assert!(layout_chain(&[tile(6, 6)], 1, 0, 0).is_none());
        assert!(layout_chain(&[tile(6, 6)], 0, 4, 0).is_none());
        assert!(layout_chain(&[tile(6, 6)], 0, 0, 4).is_none());
    }
}
