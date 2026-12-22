//! The game: a board painted by member over many sessions. A member's color,
//! count, brush and place are theirs in whatever seat they take, a save keeps
//! those and the board and nothing of the session, and the picture shows who is
//! in and what each has done.

use std::path::Path;

use engine::assets::check_folder;
use engine::prelude::*;
use mural::{BARE, BRUSHES, COLORS, Event, MEMBERS, SEATS, SIDE, TILE, Tuning, VIEW, World};

/// A run of `script`, with no one in the seats it does not name.
fn run_of(tuning: Tuning, script: &str) -> Run<World> {
    let frames = Run::<World>::new(1, tuning.clone(), Script::parse_inline(script).unwrap()).end();
    let away = format!(" | away:{frames}").repeat(SEATS - script.split('|').count());
    let script = Script::parse_inline(&format!("{script}{away}")).unwrap();
    Run::new(1, tuning, script)
}

fn end(script: &str) -> World {
    let run = run_of(Tuning::default(), script);
    let mut runner = run.runner();
    runner.run_to(run.end());
    runner.into_state()
}

/// Where member `member` stands.
fn place(world: &World, member: usize) -> (usize, usize) {
    let painter = &world.painters[member - 1];
    (painter.x, painter.y)
}

/// Where member `member` stands in a new world.
fn start(member: usize) -> (usize, usize) {
    place(&World::new(1, Tuning::default()), member)
}

fn painted(world: &World) -> usize {
    world.columns() * world.rows.len() - world.on_board(0)
}

/// The texts a seat's picture draws with tag `kind`.
fn texts(world: &World, seat: u32, kind: &str) -> Vec<String> {
    let mut list = DrawList::new();
    world.draw_seat(seat, &mut list);
    (list.commands().iter())
        .filter(|command| command.tag.as_ref().is_some_and(|tag| tag.kind == kind))
        .filter_map(|command| match &command.op {
            Op::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_assets_folder_is_the_asset_list_and_it_loads() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    if let Err(problems) = check_folder(&folder, World::ASSETS) {
        panic!("assets:\n{problems}");
    }
}

#[test]
fn a_seat_paints_in_the_color_of_the_member_in_it() {
    let world = end("#3 a:2 | #16 a:2 | away:2 | #1 wait:2");
    let tile = |member| {
        let (x, y) = start(member);
        world.tile(x, y)
    };
    assert_eq!((tile(3), tile(16), tile(1)), (3, 16, 0));
    assert_eq!(painted(&world), 2);
    let members: Vec<u8> = world.seats.iter().map(|seat| seat.member).collect();
    assert_eq!(members, [3, 16, 0, 1, 0, 0, 0, 0]);
    // On the picture, member 16's tile beside member 3's view of it.
    let (x, y) = start(16);
    let at = world.board_at(0) + vec2(x as f32 + 0.5, y as f32 + 0.5) * TILE;
    let picture = render(&world, Overlay::Off).to_image();
    assert_eq!(picture.pixel(at.x as u32, at.y as u32), COLORS[15]);
}

/// Alone, or in a match that is no world's, a seat is its own member.
#[test]
fn with_no_member_named_seat_0_is_member_1() {
    let world = end("a | a");
    let (x, y) = start(2);
    assert_eq!((world.seats[1].member, world.tile(x, y)), (2, 2));
    let mut alone = World::new(1, Tuning::default());
    alone.step(&Input { a: true, ..Input::NONE }, &mut Vec::new());
    assert_eq!(alone.seats[0].member, 1);
    assert!(alone.seats[1..].iter().all(|seat| seat.member == 0));
}

/// `Play alone` gives the seven other seats inputs that hold nothing, and not
/// away ones: no one is in them, on the board or in the counts, until one holds
/// something, and then they stay.
#[test]
fn alone_no_one_is_in_the_other_seats() {
    let mut world = World::new(1, Tuning::default());
    let mut inputs = [Input::NONE; SEATS];
    inputs[0].a = true;
    let step = |world: &mut World, inputs: &[Input]| {
        for _ in 0..30 {
            world.step_players(inputs, &mut Vec::new());
        }
        world.seats.iter().map(|seat| seat.member).collect::<Vec<u8>>()
    };
    assert_eq!(step(&mut world, &inputs), [1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(texts(&world, 0, "number"), ["1"]);
    let mut list = DrawList::new();
    world.draw(&mut list);
    let brushes = (list.commands().iter())
        .filter(|command| command.tag.as_ref().is_some_and(|tag| tag.kind == "brush"));
    assert_eq!(brushes.count(), 1);
    inputs[2].right = true;
    step(&mut world, &inputs);
    inputs[2] = Input::NONE;
    assert_eq!(step(&mut world, &inputs), [1, 0, 3, 0, 0, 0, 0, 0]);
    inputs[2] = Input::AWAY;
    step(&mut world, &inputs);
    inputs[2] = Input::NONE;
    assert_eq!(step(&mut world, &inputs), [1, 0, 0, 0, 0, 0, 0, 0]);
}

/// A board that v0.1 kept has seven members who did nothing: its counts leave
/// them out, and not one who only moved.
#[test]
fn a_board_of_v0_1_played_alone_shows_one_painter() {
    let small = Tuning { columns: 40, rows: 20, ..Tuning::default() };
    let mut world = World::new(1, small);
    world.step(&Input { a: true, ..Input::NONE }, &mut Vec::new());
    for painter in &mut world.painters[..SEATS] {
        painter.seen = true;
    }
    world.painters[4].x += 1;
    let loaded = World::load(1, Tuning::default(), &world.save().unwrap()).unwrap();
    assert_eq!(texts(&loaded, 0, "number"), ["1", "5"]);
}

#[test]
fn a_held_direction_moves_a_tile_waits_and_then_runs() {
    let Tuning { first, repeat, .. } = Tuning::default();
    let (x, y) = start(1);
    let at = |script: &str| place(&end(script), 1);
    assert_eq!(at("right:1"), (x + 1, y));
    assert_eq!(at(&format!("right:{first}")), (x + 1, y));
    assert_eq!(at(&format!("right:{}", first + 1)), (x + 2, y));
    assert_eq!(at(&format!("right:{}", first + 1 + 3 * repeat)), (x + 5, y));
    // Two presses are two tiles, whatever the waits.
    assert_eq!(at("down:1 wait:1 down:1"), (x, y + 2));
    assert_eq!(at("up+left:600"), (0, 0));
}

#[test]
fn b_goes_through_the_brushes_and_the_edge_cuts_them() {
    let side = |presses: usize| {
        let world = end(&format!("wait:1 {} a:1", "b:1 wait:1 ".repeat(presses)));
        painted(&world)
    };
    assert_eq!([side(0), side(1), side(2), side(3)], [1, 9, 25, 1]);
    // In the corner a brush of five has nine tiles on the board.
    let world = end("wait:1 b:1 wait:1 b:1 up+left:600 a:1");
    assert_eq!((painted(&world), world.painters[0].painted), (9, 9));
    // A `b` held as a player comes in is no press of theirs.
    assert_eq!(end("b:5").painters[0].brush, 0);
}

/// The one who left seat 0 comes back in seat 1: what is theirs is theirs there,
/// their place too.
#[test]
fn a_member_back_in_another_seat_goes_on_where_they_were() {
    let left = end("#3 wait:1 b:1 a+right:12");
    let world = end("#3 wait:1 b:1 a+right:12 away:30 #5 wait:18 | #4 wait:20 away:12 #3 wait:30");
    assert_eq!((world.seats[0].member, world.seats[1].member), (5, 3));
    assert_eq!(world.painters[2], left.painters[2]);
    assert_eq!(world.painters[2].brush, 1);
    let more = end("#3 a:1 away:9 #5 wait:20 | #4 wait:5 away:5 #3 a+down:20");
    assert!(more.painters[2].painted > 1 && more.on_board(3) > 1);
    assert_eq!(more.on_board(4), 0);
}

#[test]
fn painting_over_moves_a_tile_and_keeps_both_counts() {
    // Member 2 starts four tiles right of member 1.
    let world = end("a:1 wait:60 | wait:1 a:1 wait:1 left:1 wait:1 left:1 wait:1 left:1 wait:1 left:1 a:1 wait:40");
    let (x, y) = start(1);
    assert_eq!(world.tile(x, y), 2);
    assert_eq!((world.painters[0].painted, world.painters[1].painted), (1, 2));
    assert_eq!((world.on_board(1), world.on_board(2)), (0, 2));
}

#[test]
fn a_save_keeps_the_board_and_the_members_and_nothing_of_the_session() {
    let world = end("#3 a+right:40 | #8 wait:1 b:1 a+down:40");
    let tiles = painted(&world);
    assert_eq!(world.summary().unwrap(), format!("{tiles} tiles by 2 painters"));
    let save = world.save().unwrap();
    let loaded = World::load(1, Tuning::default(), &save).unwrap();
    assert_eq!((&loaded.rows, &loaded.painters), (&world.rows, &world.painters));
    assert!(loaded.seats.iter().all(|seat| seat.member == 0));
    assert_eq!(loaded.check_invariants(), Ok(()));
    assert_eq!(loaded.save(), Some(save));
    assert_eq!(end("a").summary().unwrap(), "1 tiles by one painter");
}

/// A world made with one size of board is that size for good, in a build whose
/// tuning says another.
#[test]
fn a_world_keeps_the_board_it_was_made_with() {
    let small = Tuning { columns: 40, rows: 20, ..Tuning::default() };
    let world = World::new(1, small.clone());
    assert_eq!((world.columns(), world.rows.len()), (40, 20));
    let mut loaded = World::load(1, Tuning::default(), &world.save().unwrap()).unwrap();
    assert_eq!((loaded.columns(), loaded.rows.len()), (40, 20));
    loaded.set_tuning(small);
    assert_eq!((loaded.columns(), loaded.rows.len()), (40, 20));
    let none = World::new(1, Tuning { columns: 0, rows: 9999, ..Tuning::default() });
    assert_eq!((none.columns(), none.rows.len()), SIDE);
}

#[test]
fn a_save_that_is_no_board_of_this_game_does_not_load() {
    let world = World::new(1, Tuning::default());
    let load = |change: &dyn Fn(&mut World)| {
        let mut wrong = world.clone();
        change(&mut wrong);
        World::load(1, Tuning::default(), &wrong.save().unwrap()).map(|_| ())
    };
    assert_eq!(load(&|_| ()), Ok(()));
    let error = load(&|world| world.rows[4].replace_range(7..8, "z")).unwrap_err();
    assert_eq!(error, "a tile is `z`, no member's");
    assert!(load(&|world| world.rows[4].clear()).unwrap_err().contains("its rows differ"));
    assert!(load(&|world| world.rows.clear()).unwrap_err().contains("0 by 0"));
    assert!(load(&|world| world.painters.truncate(8)).unwrap_err().contains("8 members"));
    assert!(load(&|world| world.painters[1].x = 5000).unwrap_err().contains("member 2"));
}

/// Everyone who was ever in has a number and a count, whoever is in now.
#[test]
fn the_counts_name_everyone_who_was_ever_in() {
    let world = end("#3 a:1 away:20 | right:5 away:1 #12 a:15");
    // Seat 1 was member 2, by its seat, before member 12 came in.
    assert_eq!(texts(&world, 1, "number"), ["2", "3", "12"]);
    assert_eq!(texts(&world, 1, "count"), ["0", "1", "1"]);
    let mut world = world;
    world.painters[2].painted = 1_234_567;
    world.painters[11].painted = 9999;
    assert_eq!(texts(&world, 1, "count"), ["0", "999k", "9999"]);
}

/// The view is on the seat's own member and never past the board's edge, and
/// one who is out of it is a number at its edge.
#[test]
fn the_view_follows_its_member_and_names_those_out_of_it() {
    let world = end("up+left:600 | right:1 wait:599");
    assert_eq!(world.board_at(0), vec2(VIEW.x, VIEW.y));
    assert_eq!(texts(&world, 0, "edge"), ["2"]);
    assert_eq!(texts(&world, 1, "edge"), ["1"]);
    assert_eq!(texts(&end("a | a"), 0, "edge"), [""; 0]);
    let world = end("down+right:900");
    let (w, h) = (world.columns() as f32 * TILE, world.rows.len() as f32 * TILE);
    assert_eq!(world.board_at(0) + vec2(w, h), vec2(VIEW.x + VIEW.w, VIEW.y + VIEW.h));
    // A board smaller than the view stands in its middle.
    let small = Tuning { columns: 20, rows: 20, ..Tuning::default() };
    let at = World::new(1, small).board_at(0);
    assert_eq!(at.x, (VIEW.w - 20.0 * TILE) / 2.0);
}

#[test]
fn a_player_hears_their_own_brush_alone() {
    let event = Event::Painted { seat: 2, member: 9, x: 1, y: 1, tiles: 1 };
    let heard: Vec<u32> = (0..SEATS as u32)
        .filter(|seat| World::sound_seat(&event, *seat).is_some())
        .collect();
    assert_eq!(heard, [2]);
}

#[test]
fn the_colors_are_sixteen_and_no_two_are_near() {
    assert_eq!((COLORS.len(), BRUSHES.len()), (MEMBERS, 3));
    for (at, one) in COLORS.iter().enumerate() {
        for two in &COLORS[at + 1..] {
            let apart = one.r.abs_diff(two.r).max(one.g.abs_diff(two.g)).max(one.b.abs_diff(two.b));
            assert!(apart >= 40, "{one:?} and {two:?}");
        }
    }
    assert_eq!(BARE, b'.');
}

#[test]
fn the_checks_pass_with_members_who_change_seats() {
    let small = Tuning { columns: 48, rows: 32, ..Tuning::default() };
    let run = run_of(
        small,
        "#3 a+right:40 away:20 #5 a+down:40 | #14 a+left:70 away:5 #3 a+b:25 | away:60 #16 a:40",
    );
    assert_eq!(check_per_step(&run), Ok(()));
    assert!(check_determinism(&run).is_ok());
    assert!(check_restore(&run).is_ok());
    let mut runner = run.runner();
    runner.run_to(run.end());
    let events: Vec<Event> = runner.events().iter().map(|framed| framed.event.clone()).collect();
    assert_eq!(check_sounds::<World>(&events), Ok(()));
}
