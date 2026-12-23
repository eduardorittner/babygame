//! Golden runs: fixed seeds, fixed inputs, known final state hashes.
//!
//! CI runs these tests twice, natively and as WebAssembly under wasmtime
//! (`cargo test --target wasm32-wasip1`). The hashes are constants in the
//! source, so both targets must reach the identical state, bit for bit.
//!
//! If you change game rules on purpose, these hashes change: update them,
//! and say so in the commit. If they change by accident, you broke
//! determinism or the save format.

mod support;

use babygame_core::{Driver, Input, Prng, World};
use support::{Faults, SimClock, SimEntropy, SimInput, SimStorage};

const GOLDEN_SEED: u64 = 20_261_221;
/// Ten minutes of play at 60 ticks per second.
const GOLDEN_TICKS: u32 = 36_000;

// Changed with the turning camera (save format v4). Two reasons: the state
// hash is the hash of the save bytes, and facing is now stored as a world
// vector (12 bytes) instead of stick percentages (2 bytes); and the input
// script now draws a camera turn too, which shifts every later draw. With
// the turn draw replaced by 0 the run still walks exactly 1_773_660 mu, the
// value before this change, so walking itself did not change.
const GOLDEN_WORLD_HASH: u64 = 0xc4b6_3a44_caef_5375;
const GOLDEN_WORLD_WALKED_MU: u64 = 1_769_640;
const GOLDEN_DRIVER_HASH: u64 = 0x0687_b494_6e83_e371;

/// Inputs straight from a PRNG, held for 20 ticks each.
fn scripted_run(seed: u64, ticks: u32, world: World) -> World {
    scripted_run_from(seed, 0, ticks, world)
}

#[test]
fn golden_world() {
    let world = scripted_run(GOLDEN_SEED, GOLDEN_TICKS, World::new(GOLDEN_SEED));
    println!(
        "world hash {:#018x}, walked {} mu",
        world.state_hash(),
        world.distance_walked_mu
    );
    assert_eq!(world.tick, u64::from(GOLDEN_TICKS));
    assert_eq!(world.state_hash(), GOLDEN_WORLD_HASH);
    assert_eq!(world.distance_walked_mu, GOLDEN_WORLD_WALKED_MU);
}

/// The whole stack (clock pacing, jump latching, autosave) with a chaotic
/// clock, so frame timing quirks are pinned down as well.
#[test]
fn golden_driver() {
    let mut storage = SimStorage::new(GOLDEN_SEED, Faults::default());
    let mut driver = Driver::boot(&mut storage, &mut SimEntropy(GOLDEN_SEED));
    let mut clock = SimClock::new(GOLDEN_SEED, true);
    let mut input = SimInput::new(GOLDEN_SEED);
    for _ in 0..GOLDEN_TICKS {
        driver.frame(&mut clock, &mut input, &mut storage);
    }
    let hash = driver.world().state_hash();
    println!("driver hash {hash:#018x}, tick {}", driver.world().tick);
    assert_eq!(hash, GOLDEN_DRIVER_HASH);
}

#[test]
fn same_seed_same_world_at_every_step() {
    let mut a = World::new(7);
    let mut b = World::new(7);
    for checkpoint in 0..50 {
        a = scripted_run(checkpoint, 500, a);
        b = scripted_run(checkpoint, 500, b);
        assert_eq!(
            a.state_hash(),
            b.state_hash(),
            "diverged at checkpoint {checkpoint}"
        );
    }
}

#[test]
fn different_seeds_differ() {
    let a = scripted_run(1, 1_000, World::new(1));
    let b = scripted_run(1, 1_000, World::new(2));
    assert_ne!(a.state_hash(), b.state_hash());
}

/// Quitting and reopening the game must not change the future.
#[test]
fn save_and_resume_is_seamless() {
    let half = GOLDEN_TICKS / 2;
    let continuous = scripted_run(9, GOLDEN_TICKS, World::new(9));

    let first_half = scripted_run(9, half, World::new(9));
    let bytes = babygame_core::save::encode(&first_half);
    let resumed = babygame_core::save::decode(&bytes).expect("valid save");
    let both_halves = scripted_run_from(9, half, GOLDEN_TICKS, resumed);
    assert_eq!(both_halves.state_hash(), continuous.state_hash());
}

/// Runs the input script up to `end`, applying only ticks from `start` on,
/// so a resumed world sees the same inputs as an uninterrupted one.
fn scripted_run_from(seed: u64, start: u32, end: u32, mut world: World) -> World {
    let mut prng = Prng::new(seed ^ 0x5eed);
    let mut input = Input::IDLE;
    for tick in 0..end {
        if tick % 20 == 0 {
            input = Input::clamped(
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-100, 100),
                prng.range_inclusive(-20, 20),
                prng.chance(1, 4),
            );
        }
        if tick >= start {
            world.tick(Input {
                jump: input.jump && tick % 20 == 0,
                ..input
            });
        }
    }
    world
}
