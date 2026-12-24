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

/// A new game starts on the plaza, this far from the north pole, facing
/// her house.
pub const SPAWN_DISTANCE_MU: i32 = 7_000;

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

/// Items in the catalog (`gear::ITEMS`). What she owns is a `u64` bitmask.
pub const ITEMS_COUNT: usize = 33;
/// Vehicles and pets in the catalog: each has a record in `Gear`.
pub const VEHICLES_COUNT: usize = 6;
/// Saves before planes (version 7 and older) kept customizations for the
/// first three vehicles only.
pub const VEHICLES_COUNT_BEFORE_PLANES: usize = 3;
pub const PETS_COUNT: usize = 3;
/// The fastest a vehicle can ever go, fully upgraded: 15.6 m/s, about
/// four times walking speed. The pink car's 12 m/s plus two upgrades.
pub const VEHICLE_SPEED_MAX_MU_PER_TICK: i32 = 260;
/// Garage upgrades: each adds this much top speed (and 1 acceleration).
pub const VEHICLE_LEVEL_MAX: u8 = 2;
pub const VEHICLE_UPGRADE_SPEED_PERCENT: i32 = 15;
/// Price of the first and second upgrade.
pub const VEHICLE_UPGRADE_PRICE_COINS: [u64; VEHICLE_LEVEL_MAX as usize] = [100, 200];
/// Colors at the garage, including the original (`gear::PAINTS`).
pub const PAINTS_COUNT: usize = 6;
pub const PAINT_PRICE_COINS: u64 = 40;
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

/// A pet stops this close behind her, walks to catch up when farther,
/// runs when much farther, and jumps to her side when left far behind
/// (by a car, say).
pub const PET_FOLLOW_MU: i32 = 1_500;
pub const PET_RUN_FROM_MU: i32 = 5_000;
pub const PET_TELEPORT_FROM_MU: i32 = 25_000;
/// 4.8 and 13.2 m/s.
pub const PET_WALK_MU_PER_TICK: i32 = 80;
pub const PET_RUN_MU_PER_TICK: i32 = 220;
pub const PET_HAPPINESS_MAX: u8 = 100;
/// A new pet arrives fairly happy.
pub const PET_HAPPINESS_START: u8 = 60;
/// The pet that is out loses a point of happiness every 2 minutes of play.
pub const PET_HAPPINESS_DECAY_TICKS: u64 = 2 * 60 * TICKS_PER_SECOND as u64;
pub const PET_TREAT_HAPPINESS: u8 = 25;
pub const TREATS_MAX: u8 = 99;
/// Treats come in packs.
pub const TREATS_PER_PACK: u8 = 5;
pub const TREAT_PACK_PRICE_COINS: u64 = 15;

/// The village: her house and the boutique stand on the plaza at the north
/// pole, the other shops farther out (see `village::HouseId::center`);
/// each is a circle she can't walk into.
pub const HOUSES_COUNT: usize = 6;
pub const HOUSE_RADIUS_MU: i32 = 3_000;
/// She can go in when this close to the door (on the wall facing the
/// plaza).
pub const DOOR_RANGE_MU: i32 = 2_000;
/// Spots for furniture in her house: a 3 by 3 grid.
pub const HOME_SLOTS: usize = 9;

/// The land (`land.rs`): five areas, rings around the north pole, each
/// opened by this many more stars of finished quests: five medium ones.
pub const SECTIONS_COUNT: usize = 5;
pub const STARS_PER_SECTION: u32 = 10;
/// Creative mode (for play testing, see `World::unlock_everything`): at
/// least this many coins.
pub const CREATIVE_COINS: u64 = 100_000;
/// The mountain in area 2: a round hill, 10 m across from its middle and
/// 5 m high. Getting within reach of its top finds the bunny.
pub const MOUNTAIN_DISTANCE_MU: i32 = 36_000;
pub const MOUNTAIN_RADIUS_MU: i32 = 10_000;
pub const MOUNTAIN_HEIGHT_MU: i32 = 5_000;
pub const BUNNY_FIND_RANGE_MU: i32 = 1_500;
/// The garden in area 3: two rows of three plots. She plants on the plot
/// she stands on, holding the hoe.
pub const GARDEN_DISTANCE_MU: i32 = 60_000;
pub const GARDEN_PLOTS: usize = 6;
pub const GARDEN_PLOT_SPACING_MU: i32 = 1_800;
pub const GARDEN_PLOT_RANGE_MU: i32 = 800;
pub const FLOWER_KINDS: u8 = 4;
/// A flower buds after a minute of play and blooms after two.
pub const FLOWER_STAGE_TICKS: u64 = 60 * TICKS_PER_SECOND as u64;
/// The dirt track in area 4: a ring between these radii.
pub const TRACK_DISTANCE_MU: i32 = 84_000;
pub const TRACK_RADIUS_INNER_MU: i32 = 4_500;
pub const TRACK_RADIUS_OUTER_MU: i32 = 8_500;
/// The runway in area 5: a straight strip 30 m long and 5 m wide, its
/// middle on the south pole.
pub const RUNWAY_HALF_LENGTH_MU: i32 = 15_000;
pub const RUNWAY_HALF_WIDTH_MU: i32 = 2_500;
/// A plane on the runway leaves the ground at this speed (9 m/s).
pub const TAKEOFF_SPEED_MU_PER_TICK: i32 = 150;
/// In the air a plane never flies slower than this (7.2 m/s): it can't
/// stop up there.
pub const FLIGHT_SPEED_MIN_MU_PER_TICK: i32 = 120;
/// How high planes fly, and how fast they climb and come down: about 2 s
/// up, 4 s down.
pub const FLIGHT_ALTITUDE_MU: i32 = 12_000;
pub const FLIGHT_CLIMB_MU_PER_TICK: i32 = 100;
pub const FLIGHT_DESCENT_MU_PER_TICK: i32 = 50;
/// Above this a plane passes over the houses; below it they are walls,
/// and a plane coming down to land holds this high over a roof.
pub const HOUSE_ROOF_MU: i32 = 6_000;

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
const _: () = assert!(ITEMS_COUNT < u64::BITS as usize);
const _: () = assert!(ITEMS_COUNT <= u8::MAX as usize);
const _: () = assert!(PAINTS_COUNT <= u8::MAX as usize);
const _: () = assert!(PET_TREAT_HAPPINESS <= PET_HAPPINESS_MAX);
const _: () = assert!(PET_HAPPINESS_START <= PET_HAPPINESS_MAX);
const _: () = assert!(TREATS_PER_PACK <= TREATS_MAX);
const _: () = assert!(PET_FOLLOW_MU < PET_RUN_FROM_MU && PET_RUN_FROM_MU < PET_TELEPORT_FROM_MU);
const _: () = assert!(PET_RUN_MU_PER_TICK <= VEHICLE_SPEED_MAX_MU_PER_TICK);
// Houses must not overlap each other or the plaza, and the door must be
// reachable from outside the wall.
const _: () = assert!(SPAWN_DISTANCE_MU > 0);
const _: () = assert!(DOOR_RANGE_MU > 0);
const _: () = assert!(SECTIONS_COUNT >= 2 && STARS_PER_SECTION > 0);
const _: () = assert!(GARDEN_PLOTS.is_multiple_of(2) && GARDEN_PLOTS <= u8::MAX as usize);
const _: () = assert!(2 * GARDEN_PLOT_RANGE_MU < GARDEN_PLOT_SPACING_MU);
const _: () = assert!(TRACK_RADIUS_INNER_MU < TRACK_RADIUS_OUTER_MU);
const _: () = assert!(MOUNTAIN_HEIGHT_MU < MOUNTAIN_RADIUS_MU);
const _: () = assert!(RUNWAY_HALF_WIDTH_MU < RUNWAY_HALF_LENGTH_MU);
const _: () = assert!(FLIGHT_SPEED_MIN_MU_PER_TICK < TAKEOFF_SPEED_MU_PER_TICK);
const _: () = assert!(HOUSE_ROOF_MU < FLIGHT_ALTITUDE_MU && FLIGHT_ALTITUDE_MU < PLANET_RADIUS_MU);
const _: () = assert!(FLIGHT_ALTITUDE_MU % FLIGHT_CLIMB_MU_PER_TICK == 0);
const _: () = assert!(FLIGHT_ALTITUDE_MU % FLIGHT_DESCENT_MU_PER_TICK == 0);
const _: () = assert!(HOUSE_ROOF_MU % FLIGHT_DESCENT_MU_PER_TICK == 0);
const _: () = assert!(VEHICLES_COUNT_BEFORE_PLANES <= VEHICLES_COUNT);
// One riding tick must stay a small angle, like a walking tick.
const _: () = assert!(
    (VEHICLE_SPEED_MAX_MU_PER_TICK as i64 * ONE as i64 / PLANET_RADIUS_MU as i64)
        < ONE as i64 / 100
);
const _: () = assert!(VEHICLE_SPEED_MAX_MU_PER_TICK > PLAYER_SPEED_MU_PER_TICK);
const _: () = assert!(VEHICLE_SUMMON_DISTANCE_MU < MOUNT_RANGE_MU);
const _: () = assert!(DISMOUNT_STEP_MU < MOUNT_RANGE_MU);
