//! Mural: a board of tiles that a few friends paint together, over as many
//! evenings as they like, in a shared world (A191 of the engine). Eight play at
//! once and sixteen may be members. It is made to try shared worlds with
//! people: who comes and goes, in which seat, and what the world kept of it
//! shows on the board and in the line of counts over it.
//!
//! What is a person's, their color, their count, their brush and where they
//! stand, is by member, so it is theirs in every session whatever seat they
//! take. What is of the session, who is in which seat and what a held
//! direction is doing, is by seat, and no save has it.
//!
//! Alone, or in a match that is no world's, no member is named, and seat 0 is
//! member 1, seat 1 member 2. Alone the other seats are not away, they only
//! hold nothing, so there a seat past the first is empty until it holds
//! something.
//!
//! Its tuning is `tuning.toml`, its one asset is `assets/sounds.toml`, and its
//! tests are in `tests/`. `cargo sim` runs it headless; `cargo play` opens its
//! window; F3 in the shipped player shows the world's `rev`, its match, the
//! members in and their roles, and how long ago it was saved.

use engine::prelude::*;
use serde::{Deserialize, Serialize};

/// The seats, and the most members of a world: twice them.
pub const SEATS: usize = 8;
pub const MEMBERS: usize = 2 * SEATS;

/// The least and the most columns or rows of a board.
pub const SIDE: (usize, usize) = (16, 1024);

/// A tile's side in pixels.
pub const TILE: f32 = 12.0;

/// The canvas between the counts and the line of buttons, where the board is.
pub const VIEW: Rect = Rect::new(0.0, 24.0, 640.0, 325.0);

/// The sides of the brushes that `b` goes through.
pub const BRUSHES: [usize; 3] = [1, 3, 5];

/// A bare tile's letter. Member 1's tiles are `a`, member 16's `p`: a letter a
/// tile is a byte in the state, in a save and in what one who comes in is sent.
pub const BARE: u8 = b'.';
const LETTERS: &str = "abcdefghijklmnop";

/// Each member's color, member 1's first.
pub const COLORS: [Color; MEMBERS] = [
    Color::hex(0x4cc9f0),
    Color::hex(0xf8871e),
    Color::hex(0x3fb35a),
    Color::hex(0xf72585),
    Color::hex(0xf9d423),
    Color::hex(0x3a66e0),
    Color::hex(0xd62828),
    Color::hex(0x9d4edd),
    Color::hex(0xf1f1f1),
    Color::hex(0x95602f),
    Color::hex(0xb5e61d),
    Color::hex(0xffafcc),
    Color::hex(0x12908e),
    Color::hex(0x8a93a6),
    Color::hex(0x8c1f45),
    Color::hex(0x7d8f22),
];

/// The sound of `sounds.toml`.
pub const PAINT_SOUND: &str = "paint";

const BAR: HintBar = HintBar {
    spare: &["<>"],
    ..HintBar::new(Rect::new(0.0, 349.0, 640.0, 11.0))
};

/// The numbers a person tunes while watching.
///
/// `tuning.toml` is the only place the values live. It is embedded here as the
/// default, `play` watches it on disk, and `sim` replaces or overrides it per run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tuning {
    /// The board of a world made with this tuning. One that is there keeps its
    /// own.
    pub columns: usize,
    pub rows: usize,
    /// Steps from a held direction's first tile to its second, and between two
    /// after that.
    pub first: u32,
    pub repeat: u32,
    pub bg_color: Color,
    pub board_color: Color,
    pub line_color: Color,
}

impl Default for Tuning {
    /// The embedded `tuning.toml`. Panics if that file is not a complete tuning,
    /// which any test that makes a world would catch.
    fn default() -> Self {
        match parse_tuning(include_str!("../tuning.toml")) {
            Ok(tuning) => tuning,
            Err(error) => panic!("tuning.toml: {error}"),
        }
    }
}

/// A fact the game emits during a step: member `member`, in seat `seat`,
/// painted `tiles` tiles, their brush's middle at column `x`, row `y`.
///
/// As JSON: `{"type":"painted","seat":0,"member":3,"x":9,"y":5,"tiles":1}`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    Painted {
        seat: u32,
        member: u8,
        x: usize,
        y: usize,
        tiles: u32,
    },
}

/// A member's own things, which a save keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Painter {
    /// Whether they were ever in.
    pub seen: bool,
    /// The tiles they have painted, those painted over since among them.
    pub painted: u32,
    /// The tile they stand on: a column and a row.
    pub x: usize,
    pub y: usize,
    /// Which of [`BRUSHES`] they hold.
    pub brush: usize,
}

impl Painter {
    /// Member `at + 1`'s things before they were ever in, on a board of `columns`
    /// by `rows`: each begins at a place of their own round its middle.
    fn new(at: usize, columns: usize, rows: usize) -> Painter {
        Painter {
            seen: false,
            painted: 0,
            x: columns / 2 - 6 + at % 4 * 4,
            y: rows / 2 - 6 + at / 4 * 4,
            brush: 0,
        }
    }
}

/// A seat, which is of the session: no save has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seat {
    /// The member in it, or 0 while no one is.
    pub member: u8,
    /// Steps until a direction still held moves again, and whether it has
    /// moved once.
    pub wait: u32,
    pub moving: bool,
    /// Whether `b` was held the step before.
    pub b_held: bool,
}

/// The whole state of the game.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct World {
    pub tuning: Tuning,
    /// The board, a string a row and a letter a tile. Rows, since a match
    /// copies the state many times a frame, and copies short strings faster
    /// than one long one.
    pub rows: Vec<String>,
    /// Member 1's things first.
    pub painters: Vec<Painter>,
    pub seats: [Seat; SEATS],
}

/// What a save keeps.
#[derive(Serialize, Deserialize)]
struct Kept {
    rows: Vec<String>,
    painters: Vec<Painter>,
}

/// The member whose tile has letter `letter`: 0 for a bare one, and None for a
/// letter that is no tile's.
fn member_of(letter: u8) -> Option<u8> {
    match letter {
        BARE => Some(0),
        b'a'..=b'p' => Some(letter - b'a' + 1),
        _ => None,
    }
}

/// `at` moved by the sign of `axis`, kept under `end`.
fn moved(at: usize, axis: f32, end: usize) -> usize {
    if axis > 0.0 {
        (at + 1).min(end - 1)
    } else if axis < 0.0 {
        at.saturating_sub(1)
    } else {
        at
    }
}

/// Black or white, whichever reads on `color`.
fn ink_on(color: Color) -> Color {
    let bright = 3 * u32::from(color.r) + 6 * u32::from(color.g) + u32::from(color.b);
    if bright > 1200 { Color::BLACK } else { Color::WHITE }
}

/// A count in at most four letters: `9999`, then `10k`.
fn short(count: u32) -> String {
    match count {
        0..=9999 => count.to_string(),
        _ => format!("{}k", (count / 1000).min(999)),
    }
}

/// Where the view starts along one side, in pixels of the board: on `at`, and
/// inside a board of `board` pixels, or with a smaller board in its middle.
fn view_from(at: f32, view: f32, board: f32) -> f32 {
    if board <= view {
        ((board - view) / 2.0).round()
    } else {
        (at - view / 2.0).clamp(0.0, board - view).round()
    }
}

impl World {
    /// The board's columns.
    pub fn columns(&self) -> usize {
        self.rows.first().map_or(0, String::len)
    }

    /// The member whose color the tile at column `x`, row `y` has, or 0.
    pub fn tile(&self, x: usize, y: usize) -> u8 {
        member_of(self.rows[y].as_bytes()[x]).unwrap_or(0)
    }

    /// The tiles on the board now in member `member`'s color, or bare for 0.
    pub fn on_board(&self, member: u8) -> usize {
        let letter = if member == 0 { BARE } else { b'a' + member - 1 };
        let in_row = |row: &String| row.bytes().filter(|tile| *tile == letter).count();
        self.rows.iter().map(in_row).sum()
    }

    /// The things of the member in seat `seat`, if anyone is in it.
    pub fn painter(&self, seat: usize) -> Option<&Painter> {
        let at = usize::from(self.seats.get(seat)?.member).checked_sub(1)?;
        self.painters.get(at)
    }

    /// The board's top-left corner on the canvas in seat `seat`'s view: the
    /// view is on its member, or on the board's middle with no one in it.
    pub fn board_at(&self, seat: usize) -> Vec2 {
        let (columns, rows) = (self.columns(), self.rows.len());
        let (x, y) = match self.painter(seat) {
            Some(painter) => (painter.x, painter.y),
            None => (columns / 2, rows / 2),
        };
        let along = |at: usize, view: f32, count: usize| {
            view_from((at as f32 + 0.5) * TILE, view, count as f32 * TILE)
        };
        vec2(
            VIEW.x - along(x, VIEW.w, columns),
            VIEW.y - along(y, VIEW.h, rows),
        )
    }

    /// Paints with member `member`'s brush, and gives how many tiles changed.
    fn paint(&mut self, member: u8) -> u32 {
        let at = usize::from(member) - 1;
        let Painter { x, y, brush, .. } = self.painters[at];
        let reach = BRUSHES[brush] / 2;
        let letter = &LETTERS[at..=at];
        let columns = self.columns();
        let mut tiles = 0;
        let last_row = (y + reach + 1).min(self.rows.len());
        for row in &mut self.rows[y.saturating_sub(reach)..last_row] {
            for x in x.saturating_sub(reach)..(x + reach + 1).min(columns) {
                if row.as_bytes()[x] != letter.as_bytes()[0] {
                    row.replace_range(x..=x, letter);
                    tiles += 1;
                }
            }
        }
        self.painters[at].painted += tiles;
        tiles
    }

    /// Seat `seat`'s board: its color, a line each eight tiles, and the tiles in
    /// view, neighbors of one color as one rectangle.
    fn draw_board(&self, at: Vec2, d: &mut DrawList) {
        let (columns, rows) = (self.columns(), self.rows.len());
        let board = Rect::new(at.x, at.y, columns as f32 * TILE, rows as f32 * TILE);
        d.rect(board, self.tuning.board_color).tag("board", 0);
        // The columns and rows in view.
        let seen = |start: f32, from: f32, view: f32, count: usize| {
            let first = ((from - start) / TILE).floor().max(0.0) as usize;
            let end = ((from + view - start) / TILE).ceil().max(0.0) as usize;
            first..end.min(count)
        };
        let across = seen(at.x, VIEW.x, VIEW.w, columns);
        let down = seen(at.y, VIEW.y, VIEW.h, rows);
        for x in across.clone().filter(|x| x % 8 == 0) {
            let line = Rect::new(at.x + x as f32 * TILE, board.y, 1.0, board.h);
            d.rect(line, self.tuning.line_color).tag("line", 0);
        }
        for y in down.clone().filter(|y| y % 8 == 0) {
            let line = Rect::new(board.x, at.y + y as f32 * TILE, board.w, 1.0);
            d.rect(line, self.tuning.line_color).tag("line", 1);
        }
        for y in down {
            let row = self.rows[y].as_bytes();
            let mut x = across.start;
            while x < across.end {
                let same = row[x..across.end].iter().take_while(|tile| **tile == row[x]);
                let run = same.count();
                if let Some(color) = member_of(row[x])
                    .and_then(|member| usize::from(member).checked_sub(1))
                    .map(|at| COLORS[at])
                {
                    let from = at + vec2(x as f32 * TILE, y as f32 * TILE);
                    d.rect(Rect::new(from.x, from.y, run as f32 * TILE, TILE), color)
                        .tag("tile", (y * columns + x) as u32);
                }
                x += run;
            }
        }
    }

    /// Every one in, as their brush on the board, or as their number at the
    /// view's edge on the side they are.
    fn draw_painters(&self, seat: u32, at: Vec2, d: &mut DrawList) {
        for (other, sat) in self.seats.iter().enumerate() {
            let Some(painter) = self.painter(other) else {
                continue;
            };
            let own = other as u32 == seat;
            let color = COLORS[usize::from(sat.member) - 1];
            let side = BRUSHES[painter.brush] as f32 * TILE;
            let middle = at + vec2(painter.x as f32 + 0.5, painter.y as f32 + 0.5) * TILE;
            let brush = Rect::new(middle.x - side / 2.0, middle.y - side / 2.0, side, side);
            let in_view = middle.x >= VIEW.x
                && middle.x < VIEW.x + VIEW.w
                && middle.y >= VIEW.y
                && middle.y < VIEW.y + VIEW.h;
            if in_view {
                let around = Rect::new(brush.x - 1.0, brush.y - 1.0, side + 2.0, side + 2.0);
                let edge = if own { Color::WHITE } else { Color::BLACK };
                d.rect_outline(brush, color).tag("brush", other as u32);
                d.rect_outline(around, edge).tag("around", other as u32);
            } else {
                let x = (middle.x - 10.0).clamp(VIEW.x + 2.0, VIEW.x + VIEW.w - 22.0);
                let y = (middle.y - 6.0).clamp(VIEW.y + 2.0, VIEW.y + VIEW.h - 14.0);
                let chip = Rect::new(x.round(), y.round(), 20.0, 12.0);
                d.rect(chip, color).tag("edge", other as u32);
                let number = sat.member.to_string();
                let left = chip.x + 10.0 - number.len() as f32 * 4.0;
                d.text(vec2(left, chip.y + 2.0), number, ink_on(color))
                    .tag("edge", other as u32);
            }
        }
    }

    /// A number and a count a member who was ever in: on their color while
    /// they are in, and in it while they are away. The seat's own has an edge.
    /// One who is away and did nothing at all has none: v0.1 kept the seven
    /// empty seats of a board played alone as members who were in.
    fn draw_counts(&self, seat: u32, d: &mut DrawList) {
        d.rect(Rect::new(0.0, 0.0, 640.0, VIEW.y), self.tuning.bg_color);
        let own = self.seats.get(seat as usize).map_or(0, |seat| seat.member);
        for (at, painter) in self.painters.iter().enumerate() {
            let (left, id) = (at as f32 * 40.0, at as u32 + 1);
            let here = self.seats.iter().any(|seat| u32::from(seat.member) == id);
            let new = Painter::new(at, self.columns(), self.rows.len());
            let idle = *painter == Painter { seen: true, ..new };
            if !painter.seen || (idle && !here) {
                continue;
            }
            let mut ink = COLORS[at];
            if here {
                d.rect(Rect::new(left + 2.0, 2.0, 36.0, 10.0), ink).tag("member", id);
                ink = ink_on(ink);
            }
            if u32::from(own) == id {
                d.rect_outline(Rect::new(left + 1.0, 1.0, 38.0, 12.0), Color::WHITE)
                    .tag("own", id);
            }
            let middle = |text: &str| left + 20.0 - text.len() as f32 * 4.0;
            let number = id.to_string();
            d.text(vec2(middle(&number), 3.0), number, ink).tag("number", id);
            let count = short(painter.painted);
            let color = if here { Color::WHITE } else { Color::GRAY };
            d.text(vec2(middle(&count), 14.0), count, color).tag("count", id);
        }
    }
}

impl Game for World {
    const NAME: &'static str = "mural";
    const TITLE: &'static str = "Mural";
    const ICON: Option<&'static [u8]> = Some(include_bytes!("../icon.png"));
    const CANVAS_SIZE: (u32, u32) = (640, 360);
    const PLAYERS: u32 = SEATS as u32;
    const NETCODE: Netcode = Netcode::Rollback;
    const JOIN_RUNNING: Joining = Joining::Friends;
    const SHARED_WORLDS: u32 = 3;

    /// Every file in `assets/`, by its path from that folder,
    /// embedded with `include_bytes!`. A test fails on a file there that this list
    /// leaves out.
    const ASSETS: &'static [AssetFile<'static>] = &[AssetFile {
        name: "sounds.toml",
        bytes: include_bytes!("../assets/sounds.toml"),
    }];

    type Tuning = Tuning;
    type Event = Event;
    type Frame = DrawList;

    fn new(_seed: u64, tuning: Tuning) -> Self {
        let columns = tuning.columns.clamp(SIDE.0, SIDE.1);
        let rows = tuning.rows.clamp(SIDE.0, SIDE.1);
        let painters = (0..MEMBERS).map(|at| Painter::new(at, columns, rows));
        World {
            rows: vec![char::from(BARE).to_string().repeat(columns); rows],
            painters: painters.collect(),
            seats: Default::default(),
            tuning,
        }
    }

    /// Seat 0 alone.
    fn step(&mut self, input: &Input, events: &mut Vec<Event>) {
        self.step_players(&[*input], events);
    }

    fn step_players(&mut self, inputs: &[Input], events: &mut Vec<Event>) {
        // Every one moves, then every one paints, in the order of the seats: of
        // two over one tile the later seat's color stays.
        let (columns, rows) = (self.columns(), self.rows.len());
        for (at, seat) in self.seats.iter_mut().enumerate() {
            let input = inputs.get(at).copied().unwrap_or(Input::AWAY);
            let own = at as u8 + 1;
            let holds = input.a || input.b || input.axis_x() != 0.0 || input.axis_y() != 0.0;
            let member = match (input.away, input.member) {
                (true, _) => 0,
                (false, 0) if at == 0 || holds || seat.member == own => own,
                (false, member) => member,
            };
            if member != seat.member {
                // They arrive, or leave. A `b` held on the way in is no press.
                *seat = Seat {
                    member,
                    b_held: true,
                    ..Seat::default()
                };
            }
            let Some(own) = usize::from(member).checked_sub(1) else {
                continue;
            };
            let painter = &mut self.painters[own];
            painter.seen = true;
            if input.b && !seat.b_held {
                painter.brush = (painter.brush + 1) % BRUSHES.len();
            }
            seat.b_held = input.b;
            if input.axis_x() == 0.0 && input.axis_y() == 0.0 {
                (seat.wait, seat.moving) = (0, false);
            } else if seat.wait > 0 {
                seat.wait -= 1;
            } else {
                painter.x = moved(painter.x, input.axis_x(), columns);
                painter.y = moved(painter.y, input.axis_y(), rows);
                let steps = match seat.moving {
                    true => self.tuning.repeat,
                    false => self.tuning.first,
                };
                seat.wait = steps.saturating_sub(1);
                seat.moving = true;
            }
        }
        for (at, input) in inputs.iter().enumerate().take(SEATS) {
            let member = self.seats[at].member;
            if !input.a || member == 0 {
                continue;
            }
            let tiles = self.paint(member);
            if tiles > 0 {
                let Painter { x, y, .. } = self.painters[usize::from(member) - 1];
                events.push(Event::Painted {
                    seat: at as u32,
                    member,
                    x,
                    y,
                    tiles,
                });
            }
        }
    }

    /// Seat 0's view.
    fn draw(&self, d: &mut DrawList) {
        self.draw_seat(0, d);
    }

    /// The view follows the seat's own member, whose brush is edged in white and
    /// everyone else's in black.
    fn draw_seat(&self, seat: u32, d: &mut DrawList) {
        d.clear(self.tuning.bg_color);
        let at = self.board_at(seat as usize);
        self.draw_board(at, d);
        self.draw_painters(seat, at, d);
        self.draw_counts(seat, d);
        let side = (self.painter(seat as usize)).map_or(1, |painter| BRUSHES[painter.brush]);
        let hints = vec![
            Hint::key(buttons::A, "paint"),
            Hint::key(buttons::B, format!("brush, now {side} wide")),
            Hint::key("<>", "move"),
        ];
        BAR.draw(&BAR.fit(hints), d);
    }

    fn sound(event: &Event) -> Option<&'static str> {
        Self::sound_seat(event, 0)
    }

    /// A player hears their own brush: eight at once would be noise.
    fn sound_seat(event: &Event, seat: u32) -> Option<&'static str> {
        let Event::Painted { seat: of, .. } = event;
        (*of == seat).then_some(PAINT_SOUND)
    }

    /// The board stays as it is, whatever size the tuning now says.
    fn set_tuning(&mut self, tuning: Tuning) {
        self.tuning = tuning;
    }

    fn save(&self) -> Option<Save> {
        Some(Save::of(&Kept {
            rows: self.rows.clone(),
            painters: self.painters.clone(),
        }))
    }

    fn summary(&self) -> Option<String> {
        let (columns, rows) = (self.columns(), self.rows.len());
        let tiles = columns * rows - self.on_board(0);
        let people = self.painters.iter().filter(|painter| painter.painted > 0);
        Some(match people.count() {
            1 => format!("{tiles} tiles by one painter"),
            people => format!("{tiles} tiles by {people} painters"),
        })
    }

    /// The board is the save's, whatever size the tuning says.
    fn load(seed: u64, tuning: Tuning, save: &Save) -> Result<Self, String> {
        let kept: Kept = save.read()?;
        let mut world = World::new(seed, tuning);
        world.rows = kept.rows;
        world.painters = kept.painters;
        world.check_invariants()?;
        Ok(world)
    }

    fn check_invariants(&self) -> Result<(), String> {
        let (columns, rows) = (self.columns(), self.rows.len());
        let fits = |side: usize| (SIDE.0..=SIDE.1).contains(&side);
        if !fits(columns) || !fits(rows) || self.rows.iter().any(|row| row.len() != columns) {
            return Err(format!("the board is {columns} by {rows} tiles, or its rows differ"));
        }
        // The tiles of each member, bare ones first, in one pass.
        let mut tiles = [0_u32; MEMBERS + 1];
        for letter in self.rows.iter().flat_map(|row| row.bytes()) {
            match member_of(letter) {
                Some(member) => tiles[usize::from(member)] += 1,
                None => return Err(format!("a tile is `{}`, no member's", letter.escape_ascii())),
            }
        }
        if self.painters.len() != MEMBERS {
            return Err(format!("there are {} members' things", self.painters.len()));
        }
        for (at, painter) in self.painters.iter().enumerate() {
            let (member, on_board) = (at + 1, tiles[at + 1]);
            if on_board > painter.painted {
                return Err(format!(
                    "member {member} has {on_board} tiles on the board and painted {}",
                    painter.painted
                ));
            }
            if painter.x >= columns || painter.y >= rows || painter.brush >= BRUSHES.len() {
                return Err(format!("member {member} is {painter:?}"));
            }
        }
        match self.seats.iter().find(|seat| usize::from(seat.member) > MEMBERS) {
            Some(seat) => Err(format!("a seat is {seat:?}")),
            None => Ok(()),
        }
    }

    /// Tiles by two members, one painted over, and a wide brush used.
    fn goals(&self, goals: &mut Goals) {
        let painters = self.painters.iter().filter(|painter| painter.painted > 0);
        let painted: u32 = self.painters.iter().map(|painter| painter.painted).sum();
        let on_board = self.columns() * self.rows.len() - self.on_board(0);
        goals.reach("two_painted", painters.count() >= 2);
        goals.reach("painted_over", painted as usize > on_board);
        goals.reach("wide_brush", self.painters.iter().any(|painter| painter.brush > 0));
    }

    /// Where each of the first four seats is, in eights.
    fn place(&self, place: &mut Place) {
        for (seat, name) in ["s0", "s1", "s2", "s3"].into_iter().enumerate() {
            if let Some(painter) = self.painter(seat) {
                place.key(name, (painter.y / 8 * SIDE.1 + painter.x / 8) as i32);
            }
        }
        if let Some(painter) = self.painter(0) {
            place.at(painter.x as i32, painter.y as i32);
        }
    }
}
