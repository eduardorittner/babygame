//! Turns real frames into deterministic ticks.
//!
//! The platform calls `Driver::frame` once per screen refresh. The driver
//! reads the clock, runs a whole number of fixed-length ticks, and autosaves.
//! It lives in the core (not the platform shell) so that frame pacing,
//! loading and save failures are covered by the same simulation tests.

use crate::constants::*;
use crate::gear::{GearCommand, GearError, GearOutcome};
use crate::input::Input;
use crate::ports::{Clock, Entropy, InputSource, Storage};
use crate::quest::{QuestCommand, QuestError, QuestOutcome};
use crate::save::{self, DecodeError};
use crate::village::{VillageCommand, VillageError, VillageOutcome};
use crate::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BootOutcome {
    NewGame,
    Loaded,
    /// A save existed but was rejected; a new game was started instead.
    SaveRejected(DecodeError),
    /// Storage could not be read; a new game was started instead.
    StorageFailed,
}

/// What one frame did. The renderer uses `alpha_permille` to interpolate
/// between the previous and the current tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub ticks: u32,
    pub alpha_permille: u32,
    pub jumped: bool,
    pub landed: bool,
    pub mounted: bool,
    pub dismounted: bool,
    pub found_bunny: bool,
    /// Her plane left the runway.
    pub took_off: bool,
    /// The time of a lap of the dirt track finished during this frame.
    pub lap_ticks: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriverStats {
    pub saves_ok: u32,
    pub saves_failed: u32,
    /// Ticks skipped because a frame needed more than `TICKS_PER_FRAME_MAX`.
    pub ticks_dropped: u64,
    /// Times the clock went backward.
    pub clock_regressions: u32,
}

pub struct Driver {
    world: World,
    boot_outcome: BootOutcome,
    time_last_us: Option<u64>,
    accumulator_us: u64,
    ticks_since_save: u32,
    /// A jump pressed during a frame that ran zero ticks must not be lost.
    jump_latched: bool,
    /// Same for getting on or off a vehicle.
    mount_latched: bool,
    /// Camera turn not yet applied, in turn units. A swipe arrives as one
    /// big amount; it is applied a little per tick so the view sweeps
    /// instead of jumping, and none of it is lost to a frame with no ticks.
    turn_pending: i32,
    stats: DriverStats,
}

impl Driver {
    pub fn boot(storage: &mut impl Storage, entropy: &mut impl Entropy) -> Driver {
        let mut buffer = [0u8; SAVE_BYTES_MAX];
        let (world, boot_outcome) = match storage.read(&mut buffer) {
            Err(_) => (World::new(entropy.seed()), BootOutcome::StorageFailed),
            Ok(0) => (World::new(entropy.seed()), BootOutcome::NewGame),
            Ok(length) => {
                assert!(length <= SAVE_BYTES_MAX);
                match save::decode(&buffer[..length]) {
                    Ok(world) => (world, BootOutcome::Loaded),
                    Err(error) => (World::new(entropy.seed()), BootOutcome::SaveRejected(error)),
                }
            }
        };
        world.assert_invariants();
        Driver {
            world,
            boot_outcome,
            time_last_us: None,
            accumulator_us: 0,
            ticks_since_save: 0,
            jump_latched: false,
            mount_latched: false,
            turn_pending: 0,
            stats: DriverStats::default(),
        }
    }

    pub fn frame(
        &mut self,
        clock: &mut impl Clock,
        input_source: &mut impl InputSource,
        storage: &mut impl Storage,
    ) -> Frame {
        let input = input_source.poll();
        input.assert_valid();
        self.jump_latched |= input.jump;
        self.mount_latched |= input.mount;
        self.turn_pending = (self.turn_pending + i32::from(input.turn))
            .clamp(-CAMERA_TURN_PENDING_MAX, CAMERA_TURN_PENDING_MAX);

        self.accumulator_us += self.elapsed_us(clock.now_us());
        let mut frame = Frame::default();
        while self.accumulator_us >= TICK_DURATION_US && frame.ticks < TICKS_PER_FRAME_MAX {
            self.accumulator_us -= TICK_DURATION_US;
            let turn = self
                .turn_pending
                .clamp(-CAMERA_TURN_PER_TICK_MAX, CAMERA_TURN_PER_TICK_MAX);
            self.turn_pending -= turn;
            let events = self.world.tick(Input {
                turn: turn as i8,
                jump: self.jump_latched,
                mount: self.mount_latched,
                ..input
            });
            self.jump_latched = false;
            self.mount_latched = false;
            frame.ticks += 1;
            frame.jumped |= events.jumped;
            frame.landed |= events.landed;
            frame.mounted |= events.mounted;
            frame.dismounted |= events.dismounted;
            frame.found_bunny |= events.found_bunny;
            frame.took_off |= events.took_off;
            frame.lap_ticks = events.lap_ticks.or(frame.lap_ticks);
        }
        if self.accumulator_us >= TICK_DURATION_US {
            self.stats.ticks_dropped += self.accumulator_us / TICK_DURATION_US;
            self.accumulator_us %= TICK_DURATION_US;
        }
        assert!(self.accumulator_us < TICK_DURATION_US);
        assert!(frame.ticks <= TICKS_PER_FRAME_MAX);
        frame.alpha_permille = (self.accumulator_us * 1000 / TICK_DURATION_US) as u32;

        self.ticks_since_save += frame.ticks;
        if self.ticks_since_save >= SAVE_INTERVAL_TICKS {
            self.save(storage);
        }
        frame
    }

    /// Applies a quest command from the menu, between ticks, and saves at
    /// once if it changed anything: a finished chore must not be lost to an
    /// app killed before the next autosave. A refused command changes
    /// nothing and is not saved.
    pub fn apply(
        &mut self,
        command: QuestCommand,
        storage: &mut impl Storage,
    ) -> Result<QuestOutcome, QuestError> {
        let outcome = self.world.quests.apply(command)?;
        self.world.assert_invariants();
        self.save(storage);
        Ok(outcome)
    }

    /// Applies an inventory command, between ticks, and saves at once if
    /// it changed anything, like `apply`.
    pub fn apply_gear(
        &mut self,
        command: GearCommand,
        storage: &mut impl Storage,
    ) -> Result<GearOutcome, GearError> {
        let outcome = self.world.apply_gear(command)?;
        self.save(storage);
        Ok(outcome)
    }

    /// Applies a village command (doors, shops, decorating), between
    /// ticks, and saves at once if it changed anything, like `apply`.
    pub fn apply_village(
        &mut self,
        command: VillageCommand,
        storage: &mut impl Storage,
    ) -> Result<VillageOutcome, VillageError> {
        let outcome = self.world.apply_village(command)?;
        self.save(storage);
        Ok(outcome)
    }

    /// Writes the world now. Autosave calls it; the platform may call it too
    /// (for example when the page is about to be hidden).
    pub fn save(&mut self, storage: &mut impl Storage) {
        // Reset even on failure: retry at the next interval, not every frame.
        self.ticks_since_save = 0;
        match storage.write(&save::encode(&self.world)) {
            Ok(()) => self.stats.saves_ok += 1,
            Err(_) => self.stats.saves_failed += 1,
        }
    }

    fn elapsed_us(&mut self, now_us: u64) -> u64 {
        let elapsed_us = match self.time_last_us {
            None => 0,
            Some(last_us) if now_us < last_us => {
                self.stats.clock_regressions += 1;
                0
            }
            Some(last_us) => now_us - last_us,
        };
        self.time_last_us = Some(now_us);
        elapsed_us.min(FRAME_ELAPSED_MAX_US)
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    /// Creative mode: see `World::unlock_everything`. Saved at once.
    pub fn unlock_everything(&mut self, storage: &mut impl Storage) {
        self.world.unlock_everything();
        self.save(storage);
    }

    pub fn boot_outcome(&self) -> BootOutcome {
        self.boot_outcome
    }

    pub fn stats(&self) -> DriverStats {
        self.stats
    }
}
