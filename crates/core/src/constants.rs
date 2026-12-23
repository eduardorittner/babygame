//! Every limit and tuning value in one place, with its unit in the name.
//!
//! Units: `_MU` = milliunits (1 world unit = 1 meter = 1000 mu),
//! `_US` = microseconds, `_PER_TICK` = per simulation tick. Directions are
//! fixed-point unit vectors where [`ONE`] stands for 1.0.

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

/// Fixed-point 1.0 for direction vectors. 2^24 keeps products of two
/// components (2^48) and sums of three squares (2^50) well inside i64/u64.
pub const ONE: i32 = 1 << 24;
/// How far a normalized vector's length may stray from `ONE` (rounding).
pub const UNIT_LENGTH_TOLERANCE: i64 = 4;
/// How far `dot(position, forward) / ONE` may stray from 0 (rounding).
pub const ORTHOGONAL_TOLERANCE: i64 = 8;

/// Small enough to walk around in about a minute: 2 * pi * 38 m / 4 m/s.
pub const PLANET_RADIUS_MU: i32 = 38_000;
/// 4 m/s, a brisk walk.
pub const PLAYER_SPEED_MU_PER_TICK: i32 = 67;
/// The angle one full-speed tick turns the player around the planet's
/// center, in `ONE` = 1 radian. Small enough that the chord approximates
/// the arc to better than one part in a million.
pub const PLAYER_STEP_ANGLE: i32 =
    (PLAYER_SPEED_MU_PER_TICK as i64 * ONE as i64 / PLANET_RADIUS_MU as i64) as i32;
/// How lazily the camera's forward direction turns toward the walking
/// direction: each tick it becomes `forward * WEIGHT + walk`, normalized.
/// 40 gives a turn rate of about 86 degrees per second when walking sideways.
pub const CAMERA_FOLLOW_WEIGHT: i32 = 40;
/// `Input::turn` units in one radian.
pub const CAMERA_TURN_UNITS_PER_RADIAN: i32 = 100;
/// The most the camera turns in one tick, in turn units: 0.2 rad, about
/// 690 degrees per second, so even a fast swipe catches up within a blink.
pub const CAMERA_TURN_PER_TICK_MAX: i32 = 20;
/// Turn the driver holds for the next ticks, at most: one full turn.
pub const CAMERA_TURN_PENDING_MAX: i32 = 628;

pub const PLAYER_JUMP_VELOCITY_MU_PER_TICK: i32 = 120;
pub const GRAVITY_MU_PER_TICK: i32 = 6;
/// Loose upper bound on jump height (the exact peak is about half this).
pub const PLAYER_ALTITUDE_MAX_MU: i32 =
    PLAYER_JUMP_VELOCITY_MU_PER_TICK * PLAYER_JUMP_VELOCITY_MU_PER_TICK / GRAVITY_MU_PER_TICK;

/// Input axes are percentages of full stick deflection.
pub const INPUT_AXIS_MAX: i8 = 100;

/// Attempts at drawing a random start direction before using a fixed one.
pub const SPAWN_ATTEMPTS_MAX: u32 = 32;

/// Autosave cadence: every 5 seconds of play.
pub const SAVE_INTERVAL_TICKS: u32 = 300;
/// Room for the save format to grow without changing the storage port.
/// The quest log makes up almost all of a save (see `save.rs`).
pub const SAVE_BYTES_MAX: usize = 8192;

/// Open quests at once. A to-do list longer than this stops being a game.
pub const QUESTS_MAX: usize = 64;
/// A quest title's limit in UTF-8 bytes: about 80 letters, or 40 accented
/// ones ("louça" is 6 bytes for 5 letters).
pub const QUEST_TITLE_BYTES_MAX: usize = 80;
pub const QUEST_STARS_MAX: u8 = 3;
/// Coins for completing a quest of 1, 2 and 3 stars. More important quests
/// pay more than proportionally, so the stars mean something.
pub const QUEST_REWARD_COINS: [u64; QUEST_STARS_MAX as usize] = [10, 25, 50];

/// Items in the catalog (`gear::ITEMS`). What she owns is a `u32` bitmask.
pub const ITEMS_COUNT: usize = 14;
/// The fastest vehicle, 12 m/s: three times walking speed.
pub const VEHICLE_SPEED_MAX_MU_PER_TICK: i32 = 200;
/// Speed lost per tick when the stick is let go (or held less far).
pub const VEHICLE_BRAKE_MU_PER_TICK: i32 = 6;
/// Steering amounts (`VehicleStats::steer_units_per_tick`) in one radian.
pub const STEER_UNITS_PER_RADIAN: i32 = 100;
/// She can get on a vehicle at most this far away: a step or two.
pub const MOUNT_RANGE_MU: i32 = 2_000;
/// A vehicle summoned from the bag parks this far in front of her, inside
/// mount range, so she can hop right on.
pub const VEHICLE_SUMMON_DISTANCE_MU: i32 = 1_300;
/// Getting off, she steps this far to the vehicle's left.
pub const DISMOUNT_STEP_MU: i32 = 800;

// Compile-time checks: the limits must agree with each other.
const _: () = assert!(TICK_DURATION_US * TICKS_PER_SECOND as u64 >= 1_000_000);
const _: () = assert!(FRAME_ELAPSED_MAX_US / TICK_DURATION_US <= TICKS_PER_FRAME_MAX as u64);
const _: () = assert!(PLAYER_STEP_ANGLE > 0 && PLAYER_STEP_ANGLE < ONE / 100);
const _: () = assert!(CAMERA_FOLLOW_WEIGHT > 1 && CAMERA_FOLLOW_WEIGHT < 64);
const _: () = assert!(CAMERA_TURN_PER_TICK_MAX <= INPUT_AXIS_MAX as i32);
const _: () = assert!(CAMERA_TURN_PENDING_MAX >= INPUT_AXIS_MAX as i32);
const _: () = assert!(GRAVITY_MU_PER_TICK > 0);
const _: () = assert!(PLAYER_JUMP_VELOCITY_MU_PER_TICK % GRAVITY_MU_PER_TICK == 0);
const _: () = assert!(PLAYER_ALTITUDE_MAX_MU < PLANET_RADIUS_MU);
const _: () = assert!(QUESTS_MAX <= u8::MAX as usize);
const _: () = assert!(QUEST_TITLE_BYTES_MAX <= u8::MAX as usize);
const _: () = assert!(QUEST_REWARD_COINS[0] > 0);
const _: () = assert!(ITEMS_COUNT < u32::BITS as usize);
// One riding tick must stay a small angle, like a walking tick.
const _: () = assert!(
    (VEHICLE_SPEED_MAX_MU_PER_TICK as i64 * ONE as i64 / PLANET_RADIUS_MU as i64)
        < ONE as i64 / 100
);
const _: () = assert!(VEHICLE_SPEED_MAX_MU_PER_TICK > PLAYER_SPEED_MU_PER_TICK);
const _: () = assert!(VEHICLE_SUMMON_DISTANCE_MU < MOUNT_RANGE_MU);
const _: () = assert!(DISMOUNT_STEP_MU < MOUNT_RANGE_MU);
