//! The game under rollback, with no window and no network: eight clients over
//! the engine's packet link in memory, which is late and loses packets by a
//! seed, each seat a member of a shared world who is not its number. All must
//! settle on the world `sim` gives for the inputs they held.
//!
//! `cargo test --release --test rollback -- --nocapture` prints what a match
//! costs by the size of the board: the copy of the state is the cost, and the
//! engine's guide says half a megabyte is where to stop.

// The one place a clock is read: what the steps cost is the question here.
// The game itself reads none.
#![allow(clippy::disallowed_types)]

use std::time::{Duration, Instant};

use engine::prelude::*;
use mural::{SEATS, Tuning, World};
use net::{DirectRelay, PacketHub, Rollback, RollbackLink};

/// The window the shipped player plays a rollback match with.
const WINDOW: u32 = 12;

/// The member in each seat: none the seat's own number.
const MEMBERS: [u8; SEATS] = [16, 3, 9, 1, 12, 7, 5, 14];

/// What seat `seat` holds at frame `frame`: it walks a square with its brush
/// down, turns at a time of its own, and changes its brush now and then.
fn held(seat: u32, frame: u64) -> Input {
    let leg = (frame / (17 + u64::from(seat) * 3)) % 4;
    Input {
        right: leg == 0,
        down: leg == 1,
        left: leg == 2,
        up: leg == 3,
        a: frame % 40 < 32,
        b: frame % 97 == u64::from(seat),
        ..Input::NONE
    }
}

struct Client {
    seat: u32,
    link: RollbackLink<World, DirectRelay<net::MemoryPackets>>,
    settled: Vec<Vec<Input>>,
    again: u64,
    longest: Duration,
    total: Duration,
    ticks: u64,
}

impl Client {
    fn new(hub: &PacketHub, seat: u32, tuning: &Tuning) -> Client {
        let relay = DirectRelay::new(SEATS as u32, seat, 7, hub.packets(seat));
        let mut rollback = Rollback::new(SEATS as u32, seat, 0, WINDOW);
        for (seat, member) in MEMBERS.into_iter().enumerate() {
            rollback.member(seat as u32, member);
        }
        Client {
            seat,
            link: RollbackLink::new(rollback, relay, World::new(1, tuning.clone())),
            settled: Vec::new(),
            again: 0,
            longest: Duration::ZERO,
            total: Duration::ZERO,
            ticks: 0,
        }
    }

    fn done(&self, end: u64) -> bool {
        self.link.frame() >= end && self.settled.len() as u64 >= end
    }

    /// One display frame, as the player's window does it.
    fn tick(&mut self, end: u64) {
        let began = Instant::now();
        let mut events = Vec::new();
        self.again += self.link.poll(&mut events, &mut self.settled).unwrap();
        if self.link.frame() < end {
            let local = held(self.seat, self.link.frame());
            self.link.step(local, &mut events, &mut self.settled);
        }
        let took = began.elapsed();
        self.longest = self.longest.max(took);
        self.total += took;
        self.ticks += 1;
    }
}

/// The world `sim` gives for a match's settled inputs.
fn sim(settled: &[Vec<Input>], tuning: &Tuning) -> World {
    let mut script = Script::new();
    for inputs in settled {
        script.add(inputs, 1);
    }
    let run = Run::<World>::new(1, tuning.clone(), script);
    let mut runner = run.runner();
    runner.run_to(run.end());
    runner.into_state()
}

/// A client a seat plays `end` frames on a board of `columns` by `rows` over a
/// link whose packets take 2 to 6 ticks and a tenth of which are lost.
fn played(columns: usize, rows: usize, end: u64) -> Vec<Client> {
    let tuning = Tuning {
        columns,
        rows,
        ..Tuning::default()
    };
    let hub = PacketHub::new(SEATS as u32, 11, (2, 6), 100);
    let mut clients: Vec<Client> = (0..SEATS as u32)
        .map(|seat| Client::new(&hub, seat, &tuning))
        .collect();
    for _ in 0..end * 4 {
        if clients.iter().all(|client| client.done(end)) {
            break;
        }
        hub.tick();
        for client in &mut clients {
            client.tick(end);
        }
    }
    assert!(clients.iter().all(|client| client.done(end)), "the match did not end");
    let first = &clients[0].settled;
    assert!(clients.iter().all(|client| client.settled == *first));
    let state = sim(first, &tuning);
    for client in &clients {
        assert_eq!(client.link.rollback().desync(), None);
        assert!(*client.link.state() == state, "seat {} differs from sim", client.seat);
    }
    clients
}

#[test]
fn eight_members_who_guess_each_other_wrong_end_on_the_board_sim_gives() {
    let clients = played(192, 96, 400);
    assert!(clients.iter().all(|client| client.again > 100));
    let world = clients[0].link.state();
    for (seat, member) in MEMBERS.into_iter().enumerate() {
        assert_eq!(world.seats[seat].member, member);
        assert!(world.painters[usize::from(member) - 1].painted > 40, "{world:?}");
    }
    assert_eq!(world.painters.iter().filter(|painter| painter.seen).count(), SEATS);
}

#[test]
fn what_a_match_costs_by_the_size_of_the_board() {
    println!("board        again/frame  mean ms  longest ms");
    for (columns, rows) in [(192, 96), (1024, 512), (1024, 1024)] {
        let clients = played(columns, rows, 200);
        let worst = clients.iter().max_by_key(|client| client.total).unwrap();
        println!(
            "{:<12} {:<12.1} {:<8.2} {:.2}",
            format!("{columns}x{rows}"),
            worst.again as f64 / worst.ticks as f64,
            worst.total.as_secs_f64() * 1000.0 / worst.ticks as f64,
            worst.longest.as_secs_f64() * 1000.0,
        );
    }
}
