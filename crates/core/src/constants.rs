//! Every limit and tuning value in one place, with its unit in the name.
//!
//! Units: `_MU` = milliunits (1 world unit = 1000 mu), `_US` = microseconds,
//! `_PER_TICK` = per simulation tick.

/// Simulation rate. The core only knows ticks; the driver turns wall-clock
/// time into a whole number of ticks.
pub const TICKS_PER_SECOND: u32 = 60;
/// Rounded up from 16_666.67 us. The 0.002% drift is invisible to a player.
pub const TICK_DURATION_US: u64 = 16_667;

/// A frame that took longer than this (tab in background, phone locked) is
/// treated as this long, so the game pauses instead of fast-forwarding.
pub const FRAME_ELAPSED_MAX_US: u64 = 250_000;
/// Upper bound on ticks simulated in one frame: keeps every loop bounded.
pub const TICKS_PER_FRAME_MAX: u32 = 15;

/// Half the side of the square arena, centered on the origin.
pub const ARENA_HALF_MU: i32 = 10_000;

pub const PLAYER_RADIUS_MU: i32 = 500;
pub const PLAYER_SPEED_MU_PER_TICK: i32 = 100;
pub const PLAYER_JUMP_VELOCITY_MU_PER_TICK: i32 = 200;
pub const GRAVITY_MU_PER_TICK: i32 = 8;

pub const GEMS_COUNT: usize = 8;
pub const GEM_RADIUS_MU: i32 = 400;
/// A new gem never appears closer than this to the player or another gem.
pub const GEM_SPAWN_DISTANCE_MIN_MU: i32 = 3_000;
pub const GEM_SPAWN_ATTEMPTS_MAX: u32 = 16;

/// Input axes are percentages of full stick deflection.
pub const INPUT_AXIS_MAX: i8 = 100;

/// Autosave cadence: every 5 seconds of play.
pub const SAVE_INTERVAL_TICKS: u32 = 300;
/// Room for the save format to grow without changing the storage port.
pub const SAVE_BYTES_MAX: usize = 256;

// Compile-time checks: the limits must agree with each other.
const _: () = assert!(TICK_DURATION_US * TICKS_PER_SECOND as u64 >= 1_000_000);
const _: () = assert!(FRAME_ELAPSED_MAX_US / TICK_DURATION_US <= TICKS_PER_FRAME_MAX as u64);
const _: () = assert!(PLAYER_RADIUS_MU < ARENA_HALF_MU);
const _: () = assert!(GEM_RADIUS_MU < ARENA_HALF_MU);
const _: () = assert!(GRAVITY_MU_PER_TICK > 0);
const _: () = assert!(PLAYER_JUMP_VELOCITY_MU_PER_TICK % GRAVITY_MU_PER_TICK == 0);
const _: () = assert!(GEMS_COUNT > 0 && GEMS_COUNT <= 32);
