//! Simulated implementations of the ports. Each one is driven by its own
//! seeded PRNG, so every "random" fault is reproducible from a single seed.

#![allow(dead_code)] // Each test binary uses a different subset.

use babygame_core::constants::{INPUT_AXIS_MAX, SAVE_BYTES_MAX, TICK_DURATION_US};
use babygame_core::{Clock, Entropy, Input, InputSource, Prng, Storage, StorageError};

/// The seed for one test run: `BABYGAME_SEED` if set (to replay a failure),
/// otherwise `default`.
pub fn seed_from_env(default: u64) -> u64 {
    match std::env::var("BABYGAME_SEED") {
        Ok(text) => text.parse().expect("BABYGAME_SEED must be a u64"),
        Err(_) => default,
    }
}

pub fn env_u32(name: &str, default: u32) -> u32 {
    std::env::var(name)
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(default)
}

/// Prints the seed if the test panics, so the failure can be replayed with
/// `BABYGAME_SEED=<seed> cargo test`.
pub struct SeedGuard(pub u64);

impl Drop for SeedGuard {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("\n  replay with: BABYGAME_SEED={} cargo test\n", self.0);
        }
    }
}

pub struct SimEntropy(pub u64);

impl Entropy for SimEntropy {
    fn seed(&mut self) -> u64 {
        self.0
    }
}

/// A clock whose frames are irregular in the ways a phone is: 60 Hz with
/// jitter, 120 Hz ProMotion, dropped frames, the tab hidden for seconds, and
/// the occasional clock that goes backward.
pub struct SimClock {
    pub now_us: u64,
    prng: Prng,
    /// When false, every frame is exactly one tick long.
    chaotic: bool,
}

impl SimClock {
    pub fn new(seed: u64, chaotic: bool) -> SimClock {
        SimClock {
            now_us: 1_000_000,
            prng: Prng::new(seed),
            chaotic,
        }
    }

    fn frame_us(&mut self) -> i64 {
        if !self.chaotic {
            return TICK_DURATION_US as i64;
        }
        match self.prng.range_inclusive(0, 99) {
            0..=59 => 16_667 + i64::from(self.prng.range_inclusive(-2_000, 2_000)),
            60..=84 => 8_333,
            85..=95 => i64::from(self.prng.range_inclusive(30_000, 120_000)),
            96..=97 => i64::from(self.prng.range_inclusive(1_000_000, 30_000_000)),
            _ => -i64::from(self.prng.range_inclusive(1, 50_000)),
        }
    }
}

impl Clock for SimClock {
    fn now_us(&mut self) -> u64 {
        let frame_us = self.frame_us();
        self.now_us = self.now_us.saturating_add_signed(frame_us);
        self.now_us
    }
}

/// A player who holds the stick in one direction for a while, then changes
/// their mind, and jumps now and then, and gets on and off vehicles.
pub struct SimInput {
    prng: Prng,
    current: Input,
    hold_frames: u32,
}

impl SimInput {
    pub fn new(seed: u64) -> SimInput {
        SimInput {
            prng: Prng::new(seed),
            current: Input::IDLE,
            hold_frames: 0,
        }
    }
}

impl InputSource for SimInput {
    fn poll(&mut self) -> Input {
        if self.hold_frames == 0 {
            let max = i32::from(INPUT_AXIS_MAX);
            self.current.move_x = self.prng.range_inclusive(-max, max) as i8;
            self.current.move_z = self.prng.range_inclusive(-max, max) as i8;
            // Now and then a swipe of the camera, held for a frame.
            self.current.turn = if self.prng.chance(1, 4) {
                self.prng.range_inclusive(-max, max) as i8
            } else {
                0
            };
            self.hold_frames = self.prng.range_inclusive(1, 90) as u32;
        }
        self.hold_frames -= 1;
        let input = Input {
            jump: self.prng.chance(1, 40),
            mount: self.prng.chance(1, 60),
            ..self.current
        };
        self.current.turn = 0;
        input
    }
}

/// Fault rates, as "1 in N" (0 disables the fault).
#[derive(Clone, Copy, Default)]
pub struct Faults {
    pub read_fails_one_in: u32,
    pub write_fails_one_in: u32,
    /// The write reports success but only a prefix reaches the disk.
    pub write_torn_one_in: u32,
    /// A stored bit flips while the data sits on the disk.
    pub bit_rot_one_in: u32,
}

/// In-memory storage that misbehaves on purpose.
pub struct SimStorage {
    pub stored: Vec<u8>,
    /// True once stored data no longer equals the last successful write.
    pub damaged: bool,
    prng: Prng,
    faults: Faults,
}

impl SimStorage {
    pub fn new(seed: u64, faults: Faults) -> SimStorage {
        SimStorage {
            stored: Vec::new(),
            damaged: false,
            prng: Prng::new(seed),
            faults,
        }
    }

    fn roll(&mut self, one_in: u32) -> bool {
        one_in != 0 && self.prng.chance(1, one_in)
    }

    /// Called by the test between frames: time passes, bits may rot.
    pub fn age(&mut self) {
        if !self.stored.is_empty() && self.roll(self.faults.bit_rot_one_in) {
            let last = self.stored.len() as i32 - 1;
            let index = self.prng.range_inclusive(0, last) as usize;
            self.stored[index] ^= 1 << self.prng.range_inclusive(0, 7);
            self.damaged = true;
        }
    }
}

impl Storage for SimStorage {
    fn read(&mut self, buffer: &mut [u8; SAVE_BYTES_MAX]) -> Result<usize, StorageError> {
        if self.roll(self.faults.read_fails_one_in) {
            return Err(StorageError::Unavailable);
        }
        buffer[..self.stored.len()].copy_from_slice(&self.stored);
        Ok(self.stored.len())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), StorageError> {
        assert!(bytes.len() <= SAVE_BYTES_MAX);
        if self.roll(self.faults.write_fails_one_in) {
            return Err(StorageError::Unavailable);
        }
        if self.roll(self.faults.write_torn_one_in) {
            let kept = self.prng.range_inclusive(0, bytes.len() as i32 - 1) as usize;
            self.stored = bytes[..kept].to_vec();
            self.damaged = true;
            return Ok(());
        }
        self.stored = bytes.to_vec();
        self.damaged = false;
        Ok(())
    }
}
