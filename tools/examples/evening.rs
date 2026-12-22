//! An evening of Mural with no people: ten made-up players of one shared
//! world, each the shipped player with no window, through the hub of a local
//! server and over iroh on this machine. Player 1 owns the world, 2 and 3 are
//! hosts, and the rest are guests.
//!
//! 1. The owner opens it and seven come in while everyone paints. The ninth
//!    is told there is no seat.
//! 2. A guest leaves by `Exit`, the ninth comes in to that seat as themselves,
//!    and all eight have one board.
//! 3. The owner's player is closed with no `Exit`. The others play on.
//! 4. Both hosts leave, and the guests wait. A host comes back and it goes on
//!    from what the guests hold.
//! 5. Everyone leaves, faster than the hub takes saves, six in ten minutes, so
//!    the last save stays on the device of the host who left last, and the hub
//!    keeps the world two minutes. They open it again after that to the board as
//!    it was left, and paint in their own color.
//!
//! First `spacetime start --listen-addr 127.0.0.1:3000`, and in the engine
//! `cargo ship hub --server http://127.0.0.1:3000`; then `cargo run --release -q
//! -p tools --example evening`, with `-- --uri URI` for another server. Three
//! minutes, two of them that wait, with pictures in `out/evening`. Exit code 1 when it fails.

// The one place of the game's repository a clock is read: how long a player
// waits is the question here. The game itself reads none.
#![allow(clippy::disallowed_types)]

use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use engine::prelude::*;
use mural::{Painter, SEATS, World};
use net::{Hub, HubState, HubView, ROLE_GUEST, ROLE_HOST, SpacetimeHub};
use play::{Flow, FolderSaves, GivenToken, Held, Key, OpenLobby, Player};

const TICK: Duration = Duration::from_millis(16);

/// The longest a step of the evening waits.
const PATIENCE: Duration = Duration::from_secs(20);

const OUT: &str = "out/evening";
const PEOPLE: usize = 10;

type Mural = Player<World>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

/// One of the ten: their number in the world, and their device.
struct Person {
    number: usize,
    token: String,
}

/// `person`'s shipped player, opened now.
fn open(uri: &str, person: &Person) -> Result<Mural, String> {
    let server = uri.to_string();
    let lobby: OpenLobby = Box::new(move |token: &str| {
        Box::new(net::DirectLobby::open(
            &server,
            net::HUB_DATABASE,
            World::NAME,
            Some(token),
            net::Reach::Local,
            World::PLAYERS,
        ))
    });
    let mut player = Player::with_lobby_of(
        9,
        true,
        Box::new(FolderSaves::new(format!("{OUT}/{}", person.number))),
        Box::new(GivenToken(person.token.clone())),
        lobby,
        play::BUILD,
    )
    .map_err(|error| error.what)?;
    let server = uri.to_string();
    player.set_shared(Box::new(move |_token: &str| {
        Box::new(net::HttpSharedCloud::new(&server, net::HUB_DATABASE))
    }));
    Ok(player)
}

/// Runs `hubs` until `done` gives something, or fails with `what`.
fn hubs<T>(
    hubs: &mut [&mut SpacetimeHub],
    what: &str,
    done: impl Fn(&[HubView]) -> Option<T>,
) -> Result<T, String> {
    let began = Instant::now();
    while began.elapsed() < PATIENCE {
        let mut views = Vec::new();
        for hub in hubs.iter_mut() {
            hub.poll(TICK);
            if let Some(Err(why)) = hub.take_answer() {
                return Err(format!("{what}: the hub said {why}"));
            }
            if let HubState::Open(view) = hub.state() {
                views.push(view);
            }
        }
        if views.len() == hubs.len()
            && let Some(found) = done(&views)
        {
            return Ok(found);
        }
        thread::sleep(TICK);
    }
    Err(format!("{what} did not happen"))
}

/// The front's or the menu's lines.
fn lines(player: &Mural) -> Vec<String> {
    (player.menu_lines().or_else(|| player.front_lines())).unwrap_or_default()
}

fn has_line(player: &Mural, start: &str) -> bool {
    (lines(player).iter()).any(|line| line.trim_start_matches(['>', ' ']).starts_with(start))
}

fn playing(player: &Mural) -> bool {
    player.front_lines().is_none() && player.menu_lines().is_none()
}

/// What the player in seat `seat` holds: they paint as they walk a square.
fn keys(player: &Mural) -> &'static [Key] {
    let seat = u64::from(player.match_seat().unwrap_or(0));
    match (player.frame() / (25 + 7 * seat) + seat) % 4 {
        0 => &[Key::Space, Key::Right],
        1 => &[Key::Space, Key::Down],
        2 => &[Key::Space, Key::Left],
        _ => &[Key::Space, Key::Up],
    }
}

/// Display frames of all of `players`, who paint while they are in a match
/// and `paint` says so, until `done`.
fn wait(
    players: &mut [&mut Mural],
    paint: bool,
    what: &str,
    done: impl Fn(&[&mut Mural]) -> bool,
) -> Result<Duration, String> {
    let began = Instant::now();
    while began.elapsed() < PATIENCE {
        let frame = Instant::now();
        for player in players.iter_mut() {
            let held = if paint && playing(player) { keys(player) } else { &[] };
            player.advance(Held::of(held), TICK);
        }
        if done(players) {
            return Ok(began.elapsed());
        }
        thread::sleep(TICK.saturating_sub(frame.elapsed()));
    }
    let said: Vec<String> = (players.iter())
        .map(|player| format!("{} {:?} {:?}", player.frame(), lines(player), player.match_notice()))
        .collect();
    Err(format!("{what} did not happen in 20 s: {said:#?}"))
}

/// Presses the row that starts with `label`, in the front or the menu.
fn choose(player: &mut Mural, label: &str) -> Result<Flow, String> {
    for _ in 0..24 {
        let lines = lines(player);
        let rows: Vec<&String> = (lines.iter())
            .filter(|line| line.starts_with("> ") || line.starts_with("  "))
            .collect();
        let wanted = (rows.iter().position(|row| row[2..].starts_with(label)))
            .ok_or_else(|| format!("no row `{label}`: {lines:?}"))?;
        let chosen = rows.iter().position(|row| row.starts_with("> ")).unwrap_or(0);
        let key = match wanted.cmp(&chosen) {
            std::cmp::Ordering::Equal => Key::Enter,
            std::cmp::Ordering::Greater => Key::Down,
            std::cmp::Ordering::Less => Key::Up,
        };
        let flow = player.advance(Held::of(&[key]), TICK);
        player.advance(Held::of(&[]), TICK);
        if key == Key::Enter {
            return Ok(flow);
        }
    }
    Err(format!("the choice never reached `{label}`"))
}

/// The last of `players`, just opened, comes in to the world the others play.
/// Gives how long it was from the row pressed to all playing.
fn enter(players: &mut [&mut Mural], world: u64) -> Result<Duration, String> {
    let last = players.len() - 1;
    players[last].set_first_world(world);
    wait(players, true, "coming in", |players| {
        let most = players.iter().map(|player| player.frame()).max().unwrap_or(0);
        players.iter().all(|player| {
            playing(player) && player.match_seat().is_some() && player.frame() + 30 > most
        })
    })
}

/// All paint for `frames` more.
fn paint(players: &mut [&mut Mural], frames: u64) -> Result<(), String> {
    let from = players.iter().map(|player| player.frame()).max().unwrap_or(0);
    wait(players, true, "the painting", |players| {
        players.iter().all(|player| player.frame() >= from + frames)
    })?;
    Ok(())
}

/// Brings all to one settled frame and checks that they have one state.
fn level(players: &mut [&mut Mural]) -> Result<(), String> {
    let end = players.iter().map(|player| player.frame()).max().unwrap_or(0);
    let began = Instant::now();
    while began.elapsed() < PATIENCE && players.iter().any(|player| player.frame() < end) {
        for player in players.iter_mut() {
            let step = if player.frame() < end { TICK } else { Duration::ZERO };
            player.advance(Held::of(&[]), step);
        }
        thread::sleep(TICK);
    }
    for _ in 0..40 {
        for player in players.iter_mut() {
            player.advance(Held::of(&[]), Duration::ZERO);
        }
        thread::sleep(TICK);
    }
    let said: Vec<_> = (players.iter())
        .map(|player| (player.frame(), state_hash(player.state())))
        .collect();
    match said.iter().all(|one| *one == said[0]) {
        true => Ok(()),
        false => Err(format!("the players differ: {said:?}")),
    }
}

/// `leaver` leaves by `Exit` while `rest` go on, one of whom presses Resume.
fn leave(leaver: &mut Mural, rest: &mut [&mut Mural]) -> Result<(), String> {
    leaver.advance(Held::of(&[Key::Escape]), TICK);
    leaver.advance(Held::of(&[]), TICK);
    let mut flow = choose(leaver, "Exit")?;
    let began = Instant::now();
    while flow != Flow::Quit {
        if began.elapsed() > PATIENCE {
            return Err(format!("the leave never ended: {:?}", lines(leaver)));
        }
        flow = leaver.advance(Held::of(&[]), TICK);
        for player in rest.iter_mut() {
            player.advance(Held::of(&[]), TICK);
        }
        thread::sleep(TICK);
    }
    Ok(())
}

/// The match goes on once one of `players` presses Resume on the pause of one
/// who left or was lost.
fn go_on(players: &mut [&mut Mural]) -> Result<Duration, String> {
    let waited = wait(players, false, "the pause", |players| {
        lines(players[0]).first().is_some_and(|line| line.ends_with("left the match"))
    })?;
    choose(players[0], "Resume")?;
    wait(players, false, "the match going on", |players| {
        players.iter().all(|player| playing(player))
    })?;
    Ok(waited)
}

/// The member in each seat, 0 for none.
fn seated(player: &Mural) -> Vec<u8> {
    player.state().seats.iter().map(|seat| seat.member).collect()
}

fn board(player: &Mural) -> (Vec<String>, Vec<Painter>) {
    (player.state().rows.clone(), player.state().painters.clone())
}

fn shot(player: &Mural, name: &str) -> Result<(), String> {
    let path = format!("{OUT}/{name}.png");
    (player.window_picture(2).write_png(&path, 1)).map_err(|error| format!("{path}: {error}"))
}

fn numbers(player: &mut Mural) -> String {
    let numbers = player.match_numbers(Duration::ZERO);
    let world = numbers.and_then(|numbers| numbers.world);
    world.map_or_else(String::new, |world| world.lines().join("; "))
}

fn waiting(player: &Mural) -> bool {
    lines(player).first().is_some_and(|line| line == "Waiting for a host")
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let uri = (args.iter().position(|arg| arg == "--uri"))
        .and_then(|at| args.get(at + 1).cloned())
        .unwrap_or_else(|| "http://127.0.0.1:3000".to_string());
    if !uri.starts_with("http://127.0.0.1:") {
        return Err(format!("{uri} is not a server of this machine"));
    }
    let _ = std::fs::remove_dir_all(OUT);
    std::fs::create_dir_all(OUT).map_err(|error| error.to_string())?;
    let issuer = net::TestIssuer::start()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let people: Vec<Person> = (1..=PEOPLE)
        .map(|number| Person {
            number,
            token: issuer.token(&format!("mural-{number}-{now}"), now),
        })
        .collect();

    // Everyone has a name, and the owner makes a world on their front.
    let mut at_hub: Vec<SpacetimeHub> = (people.iter())
        .map(|person| SpacetimeHub::open(&uri, net::HUB_DATABASE, &person.token).with_worlds())
        .collect();
    for (at, hub) in at_hub.iter_mut().enumerate() {
        hubs(&mut [hub], "the hub", |_| Some(()))?;
        let name = format!("Painter {}", at + 1);
        hub.set_name(&name);
        hubs(&mut [hub], "the name", |views| (views[0].me.name == name).then_some(()))?;
    }
    let mut owner = open(&uri, &people[0])?;
    wait(&mut [&mut owner], false, "the front", |players| has_line(players[0], "Shared worlds"))?;
    choose(&mut owner, "Shared worlds")?;
    wait(&mut [&mut owner], false, "New world", |players| has_line(players[0], "New world"))?;
    choose(&mut owner, "New world")?;
    let (first, others) = at_hub.split_first_mut().ok_or("no one")?;
    let world = hubs(&mut [first], "the world", |views| {
        views[0].worlds.first().map(|world| world.id)
    })?;
    for (at, theirs) in others.iter_mut().enumerate() {
        let code = hubs(&mut [theirs], "their code", |views| Some(views[0].me.code.clone()))?;
        first.ask_friend(&code);
        let request = hubs(&mut [first, theirs], "the request", |views| {
            views[1].requests.iter().find(|one| one.incoming).map(|one| one.id)
        })?;
        theirs.answer_request(request, true);
        let who = hubs(&mut [first, theirs], "the friend", |views| {
            views[0].friends.iter().find(|friend| friend.code == code).map(|friend| friend.id.clone())
        })?;
        let role = if at < 2 { ROLE_HOST } else { ROLE_GUEST };
        first.invite_to_world(world, &who, role);
        let invite = hubs(&mut [first, theirs], "the invite", |views| {
            views[1].world_invites.first().map(|invite| invite.id)
        })?;
        theirs.answer_world_invite(invite, true);
        hubs(&mut [first, theirs], "the member", |views| {
            views[1].worlds.first().map(|_| ())
        })?;
    }
    drop(at_hub);
    println!("world   {world}, its owner, two hosts and seven guests");

    // 1. Eight come in while the others paint, and the ninth finds no seat.
    let mut players = vec![owner];
    drop(players.pop());
    for person in &people[..SEATS] {
        players.push(open(&uri, person)?);
        let mut all: Vec<&mut Mural> = players.iter_mut().collect();
        let took = enter(&mut all, world)?;
        paint(&mut all, 40)?;
        println!("1       player {} in after {:.1} s", person.number, took.as_secs_f64());
    }
    let mut ninth = open(&uri, &people[8])?;
    ninth.set_first_world(world);
    {
        let mut all: Vec<&mut Mural> = std::iter::once(&mut ninth).chain(&mut players).collect();
        wait(&mut all, true, "the ninth refused", |players| has_line(players[0], "Full, 8 of 8 in"))?;
        println!("1       the ninth is told `Full, 8 of 8 in`");
    }
    drop(ninth);
    {
        let mut all: Vec<&mut Mural> = players.iter_mut().collect();
        paint(&mut all, 240)?;
        level(&mut all)?;
    }
    shot(&players[3], "1-eight")?;
    println!("1       one board in seats {:?}; {}", seated(&players[0]), numbers(&mut players[0]));

    // 2. A guest goes, and the ninth has their seat and a color of their own.
    let mut gone = players.remove(5);
    leave(&mut gone, &mut players.iter_mut().collect::<Vec<_>>())?;
    drop(gone);
    go_on(&mut players.iter_mut().collect::<Vec<_>>())?;
    players.push(open(&uri, &people[8])?);
    {
        let mut all: Vec<&mut Mural> = players.iter_mut().collect();
        enter(&mut all, world)?;
        paint(&mut all, 120)?;
        level(&mut all)?;
    }
    let seats = seated(&players[0]);
    if seats[5] != 9 || players[0].state().painters[8].painted == 0 {
        return Err(format!("player 9 is not in seat 6 as themselves: {seats:?}"));
    }
    println!("2       player 6 left and player 9 has their seat: {seats:?}");

    // 3. The owner's player is closed as it stands.
    drop(players.remove(0));
    let took = go_on(&mut players.iter_mut().collect::<Vec<_>>())?;
    paint(&mut players.iter_mut().collect::<Vec<_>>(), 120)?;
    println!("3       the owner's player closed, seen after {:.1} s; the seven paint on", took.as_secs_f64());

    // 4. The two hosts go, and one comes back.
    for left in 0..2 {
        let mut host = players.remove(0);
        leave(&mut host, &mut players.iter_mut().collect::<Vec<_>>())?;
        drop(host);
        if left == 0 {
            go_on(&mut players.iter_mut().collect::<Vec<_>>())?;
        }
    }
    wait(&mut players.iter_mut().collect::<Vec<_>>(), false, "a host waited for", |players| {
        players.iter().all(|player| waiting(player))
    })?;
    shot(&players[0], "4-waiting")?;
    let held = board(&players[0]);
    players.push(open(&uri, &people[2])?);
    {
        let mut all: Vec<&mut Mural> = players.iter_mut().collect();
        enter(&mut all, world)?;
        paint(&mut all, 60)?;
        level(&mut all)?;
    }
    if board(&players[0]).1[2].painted <= held.1[2].painted {
        return Err("player 3 came back and painted nothing as themselves".to_string());
    }
    println!("4       five guests waited for a host, and player 3 came back to them");

    // 5. Everyone goes, a host last, and another host opens it.
    while players.len() > 1 {
        let mut guest = players.remove(0);
        leave(&mut guest, &mut players.iter_mut().collect::<Vec<_>>())?;
        drop(guest);
        go_on(&mut players.iter_mut().collect::<Vec<_>>())?;
    }
    let mut last = players.remove(0);
    leave(&mut last, &mut [])?;
    let left = board(&last);
    drop(last);
    println!("5       everyone left");
    let began = Instant::now();
    let mut host = loop {
        let mut host = open(&uri, &people[2])?;
        host.set_first_world(world);
        wait(&mut [&mut host], false, "the world opened or kept", |players| {
            (playing(players[0]) && players[0].frame() > 10) || has_line(players[0], "Kept for")
        })?;
        if playing(&host) {
            break host;
        }
        if began.elapsed() > Duration::from_secs(150) {
            return Err(format!("the world was never free: {:?}", lines(&host)));
        }
        drop(host);
        thread::sleep(Duration::from_secs(5));
    };
    if board(&host) != left {
        return Err("the board is not as it was left".to_string());
    }
    paint(&mut [&mut host], 60)?;
    let seats = seated(&host);
    if !seats.contains(&3) || board(&host).1[2].painted <= left.1[2].painted {
        return Err(format!("player 3 did not paint as themselves: {seats:?}"));
    }
    shot(&host, "5-again")?;
    println!("5       player 3 opened it to the same board, in seats {seats:?}; {}", numbers(&mut host));
    println!("        {}", host.state().summary().unwrap_or_default());
    leave(&mut host, &mut [])
}
