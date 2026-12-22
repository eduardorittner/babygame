//! Deterministic simulation testing: many seeds, each a full play-through
//! with a chaotic clock, a random player and storage that fails, tears and
//! rots. The properties below must hold for every seed.
//!
//! More seeds:   BABYGAME_SEEDS=10000 cargo test --release --test simulation
//! Replay one:   BABYGAME_SEED=1234 cargo test --test simulation

mod support;

use babygame_core::driver::BootOutcome;
use babygame_core::{Driver, Prng};
use support::{
    env_u32, seed_from_env, Faults, SeedGuard, SimClock, SimEntropy, SimInput, SimStorage,
};

const SESSIONS_PER_SEED: u32 = 6;
const FRAMES_PER_SESSION_MAX: i32 = 3_000;

#[test]
fn simulate_many_seeds() {
    let seed_first = seed_from_env(1);
    let seed_count = match std::env::var("BABYGAME_SEED") {
        Ok(_) => 1,
        Err(_) => env_u32("BABYGAME_SEEDS", 64),
    };
    for seed in seed_first..seed_first + u64::from(seed_count) {
        simulate(seed);
    }
}

fn simulate(seed: u64) {
    let _guard = SeedGuard(seed);
    let mut prng = Prng::new(seed);
    let faults = Faults {
        read_fails_one_in: 8,
        write_fails_one_in: 6,
        write_torn_one_in: 10,
        bit_rot_one_in: 4_000,
    };
    let mut storage = SimStorage::new(prng.next_u64(), faults);
    let mut clock = SimClock::new(prng.next_u64(), true);
    let mut input = SimInput::new(prng.next_u64());
    // Hash of the world as of the last save that storage accepted.
    let mut saved_hash: Option<u64> = None;

    for _session in 0..SESSIONS_PER_SEED {
        let mut driver = Driver::boot(&mut storage, &mut SimEntropy(prng.next_u64()));
        check_boot(&driver, &storage, saved_hash);
        let frames = prng.range_inclusive(1, FRAMES_PER_SESSION_MAX);
        for _ in 0..frames {
            let before = *driver.world();
            let saves_before = driver.stats().saves_ok;
            driver.frame(&mut clock, &mut input, &mut storage);
            check_frame(&before, &driver);
            if driver.stats().saves_ok > saves_before {
                saved_hash = Some(driver.world().state_hash());
            }
            storage.age();
        }
        // Half the time the app is closed cleanly with a final save,
        // half the time it is killed (iOS does this to background tabs).
        if prng.chance(1, 2) {
            let saves_before = driver.stats().saves_ok;
            driver.save(&mut storage);
            if driver.stats().saves_ok > saves_before {
                saved_hash = Some(driver.world().state_hash());
            }
        }
    }
}

/// The world never goes back in time and the distance walked never drops.
fn check_frame(before: &babygame_core::World, driver: &Driver) {
    let after = driver.world();
    assert!(after.tick >= before.tick);
    assert!(after.distance_walked_mu >= before.distance_walked_mu);
    assert!(after.check().is_ok());
}

/// Loading restores exactly the last accepted save, unless storage was
/// damaged since, in which case the damage is detected, never loaded.
fn check_boot(driver: &Driver, storage: &SimStorage, saved_hash: Option<u64>) {
    match driver.boot_outcome() {
        BootOutcome::Loaded => {
            assert!(!storage.damaged, "loaded a damaged save");
            assert_eq!(Some(driver.world().state_hash()), saved_hash);
        }
        BootOutcome::NewGame => assert!(storage.stored.is_empty()),
        BootOutcome::SaveRejected(_) => assert!(storage.damaged, "rejected a good save"),
        BootOutcome::StorageFailed => {}
    }
}
