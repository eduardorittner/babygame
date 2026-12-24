//! Save format: fixed size, little-endian, versioned, checksummed.
//!
//! Layout (version 8):
//!   magic "BBYG" | version u16 | tick u64 | prng u64
//!   | position x,y,z i32 | forward x,y,z i32
//!   | facing x,y,z i32 | altitude i32 | velocity_up i32 | grounded u8
//!   | distance_walked u64
//!   | coins u64 | quests_completed u32 | next_quest_id u32 | quest_count u8
//!   | QUESTS_MAX quest records: id u32 | stars u8 | title_length u8
//!     | title, zero-padded to QUEST_TITLE_BYTES_MAX
//!     (records past quest_count are all zeros)
//!   | owned u64 | outfit u8 | accessory u8 | vehicle u8 | riding u8
//!   | ride_speed i32 | vehicle position x,y,z i32 | vehicle heading x,y,z i32
//!   | distance_ridden u64
//!     (item ids, 0 for none; with no vehicle, its position and heading
//!     are zeros)
//!   | inside u8 (0 outside, else `HouseId::code`) | pet u8 | pet_accessory u8
//!   | treats u8 | VEHICLES_COUNT_BEFORE_PLANES records: paint u8 | level u8
//!   | PETS_COUNT happiness u8 | pet position x,y,z i32 | pet heading x,y,z i32
//!     (zeros with no pet out)
//!   | HOME_SLOTS records: furniture u8 | rotation u8 (zeros when empty)
//!   | stars_earned u32 | flowers_planted u32
//!   | GARDEN_PLOTS records: flower u8 (0 empty, else kind + 1)
//!     | planted_tick u64 (0 when empty)
//!   | laps u32 | best_lap_ticks u32 | lap u8 (0 none, 1 a lap)
//!     | quadrant u8 | direction i8 | quarters u8 | start_tick u64
//!     (all zeros with no lap)
//!   | flight u8 (0 landed, 1 flying, 2 landing)
//!   | VEHICLES_COUNT - VEHICLES_COUNT_BEFORE_PLANES records (the planes):
//!     paint u8 | level u8
//!   | checksum u32
//!
//! The checksum is FNV-1a 32 over every byte before it. Every byte has one
//! valid value for a given world (unused records and padding must be zero),
//! so a save is the world's canonical encoding and its hash is the world's
//! state hash.
//!
//! Version 7 (before planes) is the version 8 layout without the sky
//! section (flight and the planes' paint and upgrades); it loads on the
//! ground, moved out of the hangar if she stood where it now is.
//! Version 6 (before the land was cut into areas) is the version 7 layout
//! without the land section. It loads with the stars of every quest it
//! finished counted as two (medium), an empty garden and no laps, and with
//! her, her vehicle and her pet moved into the open land (and out of the
//! shops that moved there). Version 5 (before the village) is the version 6 layout with `owned` as a
//! u32 and no village section; it loads outside, with its items, no pet,
//! and nothing customized or placed. Version 4 (before items) is the
//! version 5 layout without the gear; it still loads, with the 14 items of
//! that time in the bag (they were free then) and nothing on.
//! Version 3 (before the camera could turn) stored facing as the stick
//! direction relative to the camera, `facing x,z i8`, in place of the
//! facing vector; it still loads, and the facing is turned into a vector.
//! Version 2 (before quests: the version 3 layout up to distance_walked,
//! then the checksum) still loads too, with an empty quest log. Version 1
//! (the gem arena) is rejected: those saves start a new game.

use crate::constants::{
    FLOWER_KINDS, GARDEN_PLOTS, HOME_SLOTS, INPUT_AXIS_MAX, PETS_COUNT, QUESTS_MAX,
    QUEST_TITLE_BYTES_MAX, SAVE_BYTES_MAX, VEHICLES_COUNT, VEHICLES_COUNT_BEFORE_PLANES,
};
use crate::fixed::{normalize_wide, Vec3};
use crate::gear::{Gear, ItemId, Pet, Vehicle, VehicleCustom};
use crate::hash::fnv1a_32;
use crate::land::{Garden, Lap, Planted, Track};
use crate::prng::Prng;
use crate::quest::{Quest, QuestId, QuestLog, QuestTitle, Stars};
use crate::village::{Home, HouseId, Placed};
use crate::world::{Flight, Player, World};

pub const SAVE_MAGIC: [u8; 4] = *b"BBYG";
pub const SAVE_VERSION: u16 = 8;
const HEADER_BYTES: usize = 4 + 2;
const WORLD_BYTES: usize = 8 + 8 + 12 + 12 + 12 + 4 + 4 + 1 + 8;
/// Versions 2 and 3 stored facing in 2 bytes instead of 12.
const WORLD_BYTES_V3: usize = WORLD_BYTES - 10;
const QUEST_RECORD_BYTES: usize = 4 + 1 + 1 + QUEST_TITLE_BYTES_MAX;
const QUEST_LOG_BYTES: usize = 8 + 4 + 4 + 1 + QUESTS_MAX * QUEST_RECORD_BYTES;
const GEAR_BYTES: usize = 8 + 1 + 1 + 1 + 1 + 4 + 12 + 12 + 8;
/// Version 5 stored `owned` in 4 bytes.
const GEAR_BYTES_V5: usize = GEAR_BYTES - 4;
const VILLAGE_BYTES: usize =
    1 + 1 + 1 + 1 + VEHICLES_COUNT_BEFORE_PLANES * 2 + PETS_COUNT + 12 + 12 + HOME_SLOTS * 2;
const LAND_BYTES: usize = 4 + 4 + GARDEN_PLOTS * (1 + 8) + 4 + 4 + 4 + 8;
const SKY_BYTES: usize = 1 + (VEHICLES_COUNT - VEHICLES_COUNT_BEFORE_PLANES) * 2;
const CHECKSUM_BYTES: usize = 4;
pub const SAVE_BYTES: usize = HEADER_BYTES
    + WORLD_BYTES
    + QUEST_LOG_BYTES
    + GEAR_BYTES
    + VILLAGE_BYTES
    + LAND_BYTES
    + SKY_BYTES
    + CHECKSUM_BYTES;
const SAVE_BYTES_V7: usize = SAVE_BYTES - SKY_BYTES;
const SAVE_BYTES_V6: usize = SAVE_BYTES_V7 - LAND_BYTES;
const SAVE_BYTES_V5: usize =
    HEADER_BYTES + WORLD_BYTES + QUEST_LOG_BYTES + GEAR_BYTES_V5 + CHECKSUM_BYTES;
const SAVE_BYTES_V4: usize = SAVE_BYTES_V5 - GEAR_BYTES_V5;
const SAVE_BYTES_V3: usize = HEADER_BYTES + WORLD_BYTES_V3 + QUEST_LOG_BYTES + CHECKSUM_BYTES;
const SAVE_BYTES_V2: usize = HEADER_BYTES + WORLD_BYTES_V3 + CHECKSUM_BYTES;
const _: () = assert!(SAVE_BYTES <= SAVE_BYTES_MAX);
const _: () = assert!(SAVE_BYTES_V2 == 69);

/// Why bytes from storage were rejected. These are operating errors (a
/// truncated write, a cleared browser, a newer build), not bugs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    Length,
    Magic,
    Version,
    Checksum,
    Invalid(&'static str),
}

pub fn encode(world: &World) -> [u8; SAVE_BYTES] {
    world.assert_invariants();
    let mut writer = Writer {
        buffer: [0; SAVE_BYTES],
        length: 0,
    };
    let player = &world.player;
    writer.bytes(&SAVE_MAGIC);
    writer.bytes(&SAVE_VERSION.to_le_bytes());
    writer.bytes(&world.tick.to_le_bytes());
    writer.bytes(&world.prng.state().to_le_bytes());
    writer.vec3(player.position);
    writer.vec3(player.forward);
    writer.vec3(player.facing);
    writer.bytes(&player.altitude_mu.to_le_bytes());
    writer.bytes(&player.velocity_up_mu_per_tick.to_le_bytes());
    writer.bytes(&[u8::from(player.grounded)]);
    writer.bytes(&world.distance_walked_mu.to_le_bytes());

    let log = &world.quests;
    writer.bytes(&log.coins.to_le_bytes());
    writer.bytes(&log.quests_completed.to_le_bytes());
    writer.bytes(&log.next_id.to_le_bytes());
    writer.bytes(&[log.len() as u8]);
    for quest in log.quests() {
        writer.bytes(&quest.id.0.to_le_bytes());
        writer.bytes(&[quest.stars.get(), quest.title.len() as u8]);
        writer.bytes(quest.title.padded_bytes());
    }
    // Unused records stay zero.
    writer.length += (QUESTS_MAX - log.len()) * QUEST_RECORD_BYTES;

    let gear = &world.gear;
    let id = |item: Option<ItemId>| item.map_or(0, |id| id.0);
    writer.bytes(&gear.owned.to_le_bytes());
    writer.bytes(&[
        id(gear.outfit),
        id(gear.accessory),
        id(gear.vehicle.map(|vehicle| vehicle.item)),
        u8::from(player.riding),
    ]);
    writer.bytes(&player.ride_speed_mu_per_tick.to_le_bytes());
    match gear.vehicle {
        Some(vehicle) => {
            writer.vec3(vehicle.position);
            writer.vec3(vehicle.heading);
        }
        None => writer.length += 24,
    }
    writer.bytes(&world.distance_ridden_mu.to_le_bytes());

    writer.bytes(&[
        world.inside.map_or(0, HouseId::code),
        id(gear.pet.map(|pet| pet.item)),
        id(gear.pet_accessory),
        gear.treats,
    ]);
    for custom in &gear.vehicle_custom[..VEHICLES_COUNT_BEFORE_PLANES] {
        writer.bytes(&[custom.paint, custom.level]);
    }
    writer.bytes(&gear.pet_happiness);
    match gear.pet {
        Some(pet) => {
            writer.vec3(pet.position);
            writer.vec3(pet.heading);
        }
        None => writer.length += 24,
    }
    for slot in world.home.slots {
        match slot {
            Some(placed) => writer.bytes(&[placed.item.0, placed.rotation]),
            None => writer.length += 2,
        }
    }

    writer.bytes(&world.quests.stars_earned.to_le_bytes());
    writer.bytes(&world.garden.flowers_planted.to_le_bytes());
    for plot in world.garden.plots {
        match plot {
            Some(planted) => {
                writer.bytes(&[planted.flower + 1]);
                writer.bytes(&planted.planted_tick.to_le_bytes());
            }
            None => writer.length += 9,
        }
    }
    let track = &world.track;
    writer.bytes(&track.laps.to_le_bytes());
    writer.bytes(&track.best_lap_ticks.to_le_bytes());
    match track.lap {
        Some(lap) => {
            writer.bytes(&[1, lap.quadrant, lap.direction as u8, lap.quarters]);
            writer.bytes(&lap.start_tick.to_le_bytes());
        }
        None => writer.length += 12,
    }

    writer.bytes(&[match player.flight {
        Flight::Landed => 0,
        Flight::Flying => 1,
        Flight::Landing => 2,
    }]);
    for custom in &gear.vehicle_custom[VEHICLES_COUNT_BEFORE_PLANES..] {
        writer.bytes(&[custom.paint, custom.level]);
    }

    let checksum = fnv1a_32(&writer.buffer[..writer.length]);
    writer.bytes(&checksum.to_le_bytes());
    assert_eq!(writer.length, SAVE_BYTES);
    writer.buffer
}

pub fn decode(bytes: &[u8]) -> Result<World, DecodeError> {
    if bytes.len() < HEADER_BYTES {
        return Err(DecodeError::Length);
    }
    let mut reader = Reader { bytes, offset: 0 };
    if reader.array::<4>() != SAVE_MAGIC {
        return Err(DecodeError::Magic);
    }
    let version = u16::from_le_bytes(reader.array());
    let length_expected = match version {
        2 => SAVE_BYTES_V2,
        3 => SAVE_BYTES_V3,
        4 => SAVE_BYTES_V4,
        5 => SAVE_BYTES_V5,
        6 => SAVE_BYTES_V6,
        7 => SAVE_BYTES_V7,
        SAVE_VERSION => SAVE_BYTES,
        _ => return Err(DecodeError::Version),
    };
    if bytes.len() != length_expected {
        return Err(DecodeError::Length);
    }
    let (body, checksum) = bytes.split_at(bytes.len() - CHECKSUM_BYTES);
    if fnv1a_32(body).to_le_bytes() != checksum {
        return Err(DecodeError::Checksum);
    }
    let tick = u64::from_le_bytes(reader.array());
    let prng = Prng::new(u64::from_le_bytes(reader.array()));
    let position = reader.vec3();
    let forward = reader.vec3();
    let facing = if version >= 4 {
        reader.vec3()
    } else {
        let [x, z] = reader.array::<2>();
        facing_from_stick(position, forward, x as i8, z as i8)?
    };
    let altitude_mu = reader.i32();
    let velocity_up_mu_per_tick = reader.i32();
    let grounded = match reader.array::<1>()[0] {
        0 => false,
        1 => true,
        _ => return Err(DecodeError::Invalid("grounded is not a bool")),
    };
    let distance_walked_mu = u64::from_le_bytes(reader.array());
    let quests = if version == 2 {
        QuestLog::new()
    } else {
        reader.quest_log()?
    };
    let (mut gear, riding, ride_speed_mu_per_tick, distance_ridden_mu) = match version {
        2..=4 => (Gear::before_shops(), false, 0, 0),
        5 => reader.gear(false)?,
        _ => reader.gear(true)?,
    };
    let (inside, home) = if version >= 6 {
        reader.village(&mut gear)?
    } else {
        (None, Home::new())
    };
    let (stars_earned, garden, track) = if version >= 7 {
        reader.land()?
    } else {
        // Before areas, nobody counted stars: count every quest as medium.
        let stars = quests.quests_completed.saturating_mul(2);
        (stars, Garden::new(), Track::default())
    };
    let flight = if version >= 8 {
        reader.sky(&mut gear)?
    } else {
        Flight::Landed
    };
    let mut quests = quests;
    quests.stars_earned = stars_earned;
    assert_eq!(reader.offset, bytes.len() - CHECKSUM_BYTES);

    let mut world = World {
        tick,
        prng,
        player: Player {
            position,
            forward,
            facing,
            altitude_mu,
            velocity_up_mu_per_tick,
            grounded,
            riding,
            ride_speed_mu_per_tick,
            flight,
            position_prev: position,
            forward_prev: forward,
            altitude_prev_mu: altitude_mu,
        },
        distance_walked_mu,
        quests,
        gear,
        distance_ridden_mu,
        inside,
        home,
        garden,
        track,
    };
    // Settling moves things with vector math that expects unit vectors:
    // a save broken there is left for `check` to reject.
    if version < SAVE_VERSION && vectors_are_units(&world) {
        world.settle_into_land();
    }
    // A checksum only proves the bytes are the ones we wrote. Checking the
    // invariants too means not even a bug in an old build can load as a
    // world that later trips an assertion.
    world.check().map_err(DecodeError::Invalid)?;
    Ok(world)
}

fn vectors_are_units(world: &World) -> bool {
    let player = &world.player;
    let vehicle = world
        .gear
        .vehicle
        .is_none_or(|v| v.position.is_unit() && v.heading.is_unit());
    let pet = world
        .gear
        .pet
        .is_none_or(|p| p.position.is_unit() && p.heading.is_unit());
    player.position.is_unit()
        && player.forward.is_unit()
        && player.facing.is_unit()
        && player.forward.is_orthogonal_to(player.position)
        && player.facing.is_orthogonal_to(player.position)
        && vehicle
        && pet
}

/// The world direction a version 2 or 3 facing meant: stick percentages,
/// x to the camera's right and z toward the camera. Checks what it relies
/// on first, so a bad old save is rejected instead of tripping an assert.
fn facing_from_stick(position: Vec3, forward: Vec3, x: i8, z: i8) -> Result<Vec3, DecodeError> {
    if !position.is_unit() || !forward.is_unit() || !forward.is_orthogonal_to(position) {
        return Err(DecodeError::Invalid(
            "old save with a broken position or camera",
        ));
    }
    let axis_max = INPUT_AXIS_MAX.unsigned_abs();
    if x.unsigned_abs() > axis_max || z.unsigned_abs() > axis_max || (x == 0 && z == 0) {
        return Err(DecodeError::Invalid(
            "old save facing outside the stick range",
        ));
    }
    let right = forward.cross(position).normalize();
    let (x, z) = (i64::from(x), i64::from(z));
    let axis_max = i64::from(INPUT_AXIS_MAX);
    let facing = normalize_wide(
        (i64::from(forward.x) * -z + i64::from(right.x) * x) / axis_max,
        (i64::from(forward.y) * -z + i64::from(right.y) * x) / axis_max,
        (i64::from(forward.z) * -z + i64::from(right.z) * x) / axis_max,
    );
    Ok(facing.tangent_to(position))
}

struct Writer {
    buffer: [u8; SAVE_BYTES],
    length: usize,
}

impl Writer {
    fn bytes(&mut self, bytes: &[u8]) {
        assert!(self.length + bytes.len() <= SAVE_BYTES);
        self.buffer[self.length..self.length + bytes.len()].copy_from_slice(bytes);
        self.length += bytes.len();
    }

    fn vec3(&mut self, v: Vec3) {
        self.bytes(&v.x.to_le_bytes());
        self.bytes(&v.y.to_le_bytes());
        self.bytes(&v.z.to_le_bytes());
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> [u8; N] {
        assert!(self.offset + N <= self.bytes.len());
        let mut out = [0; N];
        out.copy_from_slice(&self.bytes[self.offset..self.offset + N]);
        self.offset += N;
        out
    }

    fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.array())
    }

    fn vec3(&mut self) -> Vec3 {
        Vec3 {
            x: self.i32(),
            y: self.i32(),
            z: self.i32(),
        }
    }

    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.array())
    }

    fn quest_log(&mut self) -> Result<QuestLog, DecodeError> {
        let coins = u64::from_le_bytes(self.array());
        let quests_completed = self.u32();
        let next_id = self.u32();
        let count = usize::from(self.array::<1>()[0]);
        if count > QUESTS_MAX {
            return Err(DecodeError::Invalid("more quests than the limit"));
        }
        let mut quests = [None; QUESTS_MAX];
        for (index, slot) in quests.iter_mut().enumerate() {
            let id = self.u32();
            let [stars, title_length] = self.array::<2>();
            let title = self.array::<QUEST_TITLE_BYTES_MAX>();
            if index >= count {
                if id != 0 || stars != 0 || title_length != 0 || title != [0; QUEST_TITLE_BYTES_MAX]
                {
                    return Err(DecodeError::Invalid("unused quest record is not empty"));
                }
                continue;
            }
            let title_length = usize::from(title_length);
            if title_length > QUEST_TITLE_BYTES_MAX {
                return Err(DecodeError::Invalid("quest title longer than the limit"));
            }
            if title[title_length..].iter().any(|&byte| byte != 0) {
                return Err(DecodeError::Invalid("quest title padding is not zero"));
            }
            *slot = Some(Quest {
                id: QuestId(id),
                stars: Stars::new(stars)
                    .map_err(|_| DecodeError::Invalid("quest stars out of range"))?,
                title: QuestTitle::from_stored(&title[..title_length])
                    .map_err(|_| DecodeError::Invalid("quest title is not a valid title"))?,
            });
        }
        let mut open = [None; QUESTS_MAX];
        open[..count].copy_from_slice(&quests[..count]);
        Ok(QuestLog::from_slots(
            open,
            count,
            next_id,
            coins,
            quests_completed,
            0,
        ))
    }

    /// The gear, whether she rides, her riding speed and distance ridden.
    /// Only the byte layout is checked here; `World::check` does the rest.
    /// Versions before 6 stored `owned` in 4 bytes (`wide` false).
    fn gear(&mut self, wide: bool) -> Result<(Gear, bool, i32, u64), DecodeError> {
        let owned = if wide {
            u64::from_le_bytes(self.array())
        } else {
            u64::from(self.u32())
        };
        let [outfit, accessory, vehicle_item, riding] = self.array::<4>();
        let id = |byte: u8| (byte != 0).then_some(ItemId(byte));
        let riding = match riding {
            0 => false,
            1 => true,
            _ => return Err(DecodeError::Invalid("riding is not a bool")),
        };
        let ride_speed_mu_per_tick = self.i32();
        let position = self.vec3();
        let heading = self.vec3();
        let vehicle = match id(vehicle_item) {
            Some(item) => Some(Vehicle {
                item,
                position,
                heading,
            }),
            None if position == Vec3::default() && heading == Vec3::default() => None,
            None => return Err(DecodeError::Invalid("no vehicle, but a vehicle position")),
        };
        let distance_ridden_mu = u64::from_le_bytes(self.array());
        let gear = Gear {
            owned,
            outfit: id(outfit),
            accessory: id(accessory),
            vehicle,
            ..Gear::new()
        };
        Ok((gear, riding, ride_speed_mu_per_tick, distance_ridden_mu))
    }

    /// The house she is in and her house's furniture; the pet, treats and
    /// customizations go into `gear`. Layout only, like `gear`.
    fn village(&mut self, gear: &mut Gear) -> Result<(Option<HouseId>, Home), DecodeError> {
        let [inside, pet_item, pet_accessory, treats] = self.array::<4>();
        let inside = match inside {
            0 => None,
            code => Some(
                HouseId::from_code(code)
                    .ok_or(DecodeError::Invalid("inside a house that does not exist"))?,
            ),
        };
        let id = |byte: u8| (byte != 0).then_some(ItemId(byte));
        for custom in gear.vehicle_custom[..VEHICLES_COUNT_BEFORE_PLANES].iter_mut() {
            let [paint, level] = self.array::<2>();
            *custom = VehicleCustom { paint, level };
        }
        gear.pet_happiness = self.array::<PETS_COUNT>();
        let position = self.vec3();
        let heading = self.vec3();
        gear.pet = match id(pet_item) {
            Some(item) => Some(Pet {
                item,
                position,
                heading,
            }),
            None if position == Vec3::default() && heading == Vec3::default() => None,
            None => return Err(DecodeError::Invalid("no pet, but a pet position")),
        };
        gear.pet_accessory = id(pet_accessory);
        gear.treats = treats;
        let mut home = Home::new();
        for slot in home.slots.iter_mut() {
            let [item, rotation] = self.array::<2>();
            *slot = match id(item) {
                Some(item) => Some(Placed { item, rotation }),
                None if rotation == 0 => None,
                None => return Err(DecodeError::Invalid("an empty spot is turned")),
            };
        }
        Ok((inside, home))
    }

    /// Her flight; the planes' customizations go into `gear`. Layout
    /// only, like `gear`.
    fn sky(&mut self, gear: &mut Gear) -> Result<Flight, DecodeError> {
        let flight = match self.array::<1>()[0] {
            0 => Flight::Landed,
            1 => Flight::Flying,
            2 => Flight::Landing,
            _ => return Err(DecodeError::Invalid("a flight that does not exist")),
        };
        for custom in gear.vehicle_custom[VEHICLES_COUNT_BEFORE_PLANES..].iter_mut() {
            let [paint, level] = self.array::<2>();
            *custom = VehicleCustom { paint, level };
        }
        Ok(flight)
    }

    /// Stars earned, the garden and the track. Layout only, like `gear`.
    fn land(&mut self) -> Result<(u32, Garden, Track), DecodeError> {
        let stars_earned = self.u32();
        let mut garden = Garden::new();
        garden.flowers_planted = self.u32();
        for plot in garden.plots.iter_mut() {
            let [flower] = self.array::<1>();
            let planted_tick = u64::from_le_bytes(self.array());
            *plot = match flower {
                0 if planted_tick == 0 => None,
                0 => return Err(DecodeError::Invalid("an empty plot has a planting time")),
                code if code > FLOWER_KINDS => {
                    return Err(DecodeError::Invalid("a flower that does not exist"))
                }
                code => Some(Planted {
                    flower: code - 1,
                    planted_tick,
                }),
            };
        }
        let mut track = Track {
            laps: self.u32(),
            best_lap_ticks: self.u32(),
            lap: None,
        };
        let [present, quadrant, direction, quarters] = self.array::<4>();
        let start_tick = u64::from_le_bytes(self.array());
        track.lap = match present {
            0 if [quadrant, direction, quarters] == [0; 3] && start_tick == 0 => None,
            0 => return Err(DecodeError::Invalid("no lap, but lap bytes")),
            1 => Some(Lap {
                quadrant,
                direction: direction as i8,
                quarters,
                start_tick,
            }),
            _ => return Err(DecodeError::Invalid("lap is not a bool")),
        };
        Ok((stars_earned, garden, track))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::ONE;
    use crate::gear::{item_by_key, GearCommand, OWNED_BEFORE_SHOPS};
    use crate::input::Input;
    use crate::quest::QuestCommand;

    fn id(key: &str) -> ItemId {
        item_by_key(key).expect("in the catalog").id
    }

    /// A world from before shops (version 5 had nothing else): she walked,
    /// added quests, and rides the bike with an outfit and purse on.
    fn played_world_before_shops() -> World {
        let mut world = World::new(SEED);
        world.gear.owned = OWNED_BEFORE_SHOPS;
        for tick in 0..500u32 {
            let jump = tick % 97 == 0;
            world.tick(Input {
                move_x: 60,
                move_z: -40,
                turn: if tick < 100 { 3 } else { 0 },
                jump,
                mount: false,
            });
        }
        let titles = ["lavar a louça 🍽️", "take out the trash", "laundry"];
        for (index, text) in titles.iter().enumerate() {
            let command = QuestCommand::Add {
                title: QuestTitle::new(text).expect("valid"),
                stars: Stars::new(index as u8 + 1).expect("valid"),
            };
            world.quests.apply(command).expect("added");
        }
        let trash = world.quests.quests().nth(1).expect("three quests").id;
        world
            .quests
            .apply(QuestCommand::Complete { id: trash })
            .expect("completed");
        // Outfits change only at home; this test only needs one on.
        world.gear.outfit = Some(id("jaqueta_rock"));
        for command in [
            GearCommand::Wear {
                item: id("bolsa_coracao"),
            },
            GearCommand::Summon {
                item: id("bicicleta"),
            },
        ] {
            world.apply_gear(command).expect("applied");
        }
        // The last jump may still be in the air: land first.
        for _ in 0..60 {
            world.tick(Input::IDLE);
        }
        assert!(world.can_mount());
        world.tick(Input {
            mount: true,
            ..Input::IDLE
        });
        for _ in 0..30 {
            world.tick(Input {
                move_x: 40,
                move_z: -100,
                ..Input::IDLE
            });
        }
        assert!(world.player.riding && world.player.ride_speed_mu_per_tick > 0);
        world
    }

    /// Everything a save holds: the world above, plus a pet out with a
    /// bow, treats, a painted and upgraded bike, and furniture at home.
    fn played_world() -> World {
        let mut world = played_world_before_shops();
        for key in ["gatinho", "lacinho_pet", "cama_nuvem", "plantinha"] {
            world.gear.give(id(key));
        }
        world.gear.pet_happiness[0] = 73;
        world.gear.treats = 4;
        world.gear.vehicle_custom[0] = VehicleCustom { paint: 3, level: 2 };
        world.home.slots[0] = Some(Placed {
            item: id("cama_nuvem"),
            rotation: 1,
        });
        world.home.slots[8] = Some(Placed {
            item: id("plantinha"),
            rotation: 0,
        });
        for command in [
            GearCommand::CallPet {
                item: id("gatinho"),
            },
            GearCommand::Wear {
                item: id("lacinho_pet"),
            },
        ] {
            world.apply_gear(command).expect("applied");
        }
        for _ in 0..40 {
            world.tick(Input {
                move_z: -100,
                ..Input::IDLE
            });
        }
        // Flowers in the garden, laps on the track. One two-star quest
        // was finished, as old saves count it.
        assert_eq!(world.quests.stars_earned, 2);
        world.garden.flowers_planted = 3;
        world.garden.plots[2] = Some(Planted {
            flower: 1,
            planted_tick: world.tick - 5,
        });
        world.track = Track {
            laps: 2,
            best_lap_ticks: 900,
            lap: Some(Lap {
                quadrant: 2,
                direction: -1,
                quarters: 1,
                start_tick: world.tick - 10,
            }),
        };
        world.assert_invariants();
        world
    }

    /// Where the land section starts in version 7.
    const LAND_OFFSET: usize = SAVE_BYTES_V6 - CHECKSUM_BYTES;

    /// `world` in the version 6 layout: no land section.
    fn encode_v6(world: &World) -> Vec<u8> {
        let v7 = encode(world);
        let mut v6 = v7[..LAND_OFFSET].to_vec();
        v6.extend_from_slice(&[0; CHECKSUM_BYTES]);
        v6[4..6].copy_from_slice(&6u16.to_le_bytes());
        assert_eq!(v6.len(), SAVE_BYTES_V6);
        reseal(&mut v6);
        v6
    }

    /// Where the gear section starts in versions 5 and 6.
    const GEAR_OFFSET: usize = HEADER_BYTES + WORLD_BYTES + QUEST_LOG_BYTES;

    /// `world` in the version 5 layout: `owned` in 4 bytes, no village.
    fn encode_v5(world: &World) -> Vec<u8> {
        let v7 = encode(world);
        let mut v5 = v7[..GEAR_OFFSET + 4].to_vec();
        v5.extend_from_slice(&v7[GEAR_OFFSET + 8..GEAR_OFFSET + GEAR_BYTES]);
        v5.extend_from_slice(&[0; CHECKSUM_BYTES]);
        v5[4..6].copy_from_slice(&5u16.to_le_bytes());
        assert_eq!(v5.len(), SAVE_BYTES_V5);
        reseal(&mut v5);
        v5
    }

    /// `world` in the version 4 layout: everything but the gear.
    fn encode_v4(world: &World) -> Vec<u8> {
        let v5 = encode(world);
        let mut v4 = v5[..SAVE_BYTES_V4 - CHECKSUM_BYTES].to_vec();
        v4.extend_from_slice(&[0; CHECKSUM_BYTES]);
        v4[4..6].copy_from_slice(&4u16.to_le_bytes());
        reseal(&mut v4);
        v4
    }

    /// Replaces the checksum, so a test can reach the checks behind it.
    fn reseal(bytes: &mut [u8]) {
        let body = bytes.len() - CHECKSUM_BYTES;
        let checksum = fnv1a_32(&bytes[..body]);
        bytes[body..].copy_from_slice(&checksum.to_le_bytes());
    }

    const SEED: u64 = 0xba_b9;

    #[test]
    fn round_trip() {
        let world = played_world();
        let decoded = decode(&encode(&world)).expect("valid save");
        assert_eq!(decoded.state_hash(), world.state_hash());
        assert_eq!(decoded.player.position, world.player.position);
        assert_eq!(decoded.player.forward, world.player.forward);
        assert_eq!(decoded.prng, world.prng);
        assert_eq!(decoded.quests, world.quests);
        assert_eq!(decoded.gear, world.gear);
        assert_eq!(decoded.player.riding, world.player.riding);
        assert_eq!(
            decoded.player.ride_speed_mu_per_tick,
            world.player.ride_speed_mu_per_tick
        );
        assert_eq!(decoded.distance_ridden_mu, world.distance_ridden_mu);
        assert_eq!(decoded.home, world.home);
        assert_eq!(decoded.inside, world.inside);
        assert_eq!(decoded.garden, world.garden);
        assert_eq!(decoded.track, world.track);
        assert_eq!(decoded.quests.stars_earned, 2);
        assert!(decoded.gear.pet.is_some());
        let titles: Vec<&str> = decoded.quests.quests().map(|q| q.title.as_str()).collect();
        assert_eq!(titles, ["lavar a louça 🍽️", "laundry"]);
        assert_eq!(
            decoded.quests.coins,
            crate::constants::QUEST_REWARD_COINS[1]
        );
    }

    /// Where facing starts in every layout.
    const FACING_OFFSET: usize = HEADER_BYTES + 8 + 8 + 12 + 12;

    /// `world` in the version 3 layout, facing the given stick direction.
    fn encode_v3(world: &World, x: i8, z: i8) -> Vec<u8> {
        let v4 = encode_v4(world);
        let mut v3 = Vec::with_capacity(SAVE_BYTES_V3);
        v3.extend_from_slice(&v4[..FACING_OFFSET]);
        v3.extend_from_slice(&[x as u8, z as u8]);
        v3.extend_from_slice(&v4[FACING_OFFSET + 12..]);
        v3[4..6].copy_from_slice(&3u16.to_le_bytes());
        assert_eq!(v3.len(), SAVE_BYTES_V3);
        reseal(&mut v3);
        v3
    }

    fn assert_facing(world: &World, expected: Vec3) {
        // cos of the angle between them, as a fraction of ONE: above 0.9999.
        let cos = world.player.facing.dot(expected) / i64::from(ONE);
        assert!(cos > i64::from(ONE) - i64::from(ONE) / 10_000, "cos {cos}");
    }

    #[test]
    fn version_3_saves_load_with_their_quests_and_facing() {
        let world = played_world();
        let forward = world.player.forward;
        let right = forward.cross(world.player.position).normalize();
        let backward = Vec3 {
            x: -forward.x,
            y: -forward.y,
            z: -forward.z,
        };
        let cases = [(0, -100, forward), (100, 0, right), (0, 50, backward)];
        for (x, z, expected) in cases {
            let loaded = decode(&encode_v3(&world, x, z)).expect("version 3 still loads");
            assert_eq!(loaded.player.position, world.player.position);
            assert_eq!(loaded.player.forward, world.player.forward);
            assert_eq!(loaded.quests, world.quests);
            assert_facing(&loaded, expected);
            // And it saves as the current version from then on.
            let resaved = decode(&encode(&loaded)).expect("valid save");
            assert_eq!(resaved.state_hash(), loaded.state_hash());
        }
        for (x, z) in [(0, 0), (-128, 0), (0, 101)] {
            assert!(
                matches!(
                    decode(&encode_v3(&world, x, z)),
                    Err(DecodeError::Invalid(_))
                ),
                "facing {x},{z} accepted"
            );
        }
    }

    #[test]
    fn version_6_saves_load_with_stars_counted_and_moved_into_the_open_land() {
        let mut world = played_world();
        world.garden = Garden::new();
        world.track = Track::default();
        // One quest finished: two stars, area 1 only.
        world.quests.stars_earned = 2;
        let loaded = decode(&encode_v6(&world)).expect("version 6 still loads");
        assert_eq!(loaded.state_hash(), world.state_hash());

        // Out where area 3 is now, inside the garage that stood on the
        // plaza: she comes back to the edge of area 1, outside.
        let far = crate::land::surface_point(60_000, crate::land::quarter_turns(3));
        let mut far_world = world;
        far_world.player.riding = false;
        far_world.player.ride_speed_mu_per_tick = 0;
        far_world.gear.vehicle = None;
        far_world.gear.pet = None;
        far_world.track.lap = None;
        let mut bytes = encode_v6(&far_world);
        let position = HEADER_BYTES + 8 + 8;
        for (index, value) in [far.x, far.y, far.z].into_iter().enumerate() {
            bytes[position + 4 * index..position + 4 * index + 4]
                .copy_from_slice(&value.to_le_bytes());
        }
        let forward = Vec3::UP.tangent_to(far);
        for (index, value) in [forward.x, forward.y, forward.z].into_iter().enumerate() {
            let at = position + 12 + 4 * index;
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
            bytes[at + 12..at + 16].copy_from_slice(&value.to_le_bytes());
        }
        let inside = GEAR_OFFSET + GEAR_BYTES;
        bytes[inside] = HouseId::Garage.code();
        reseal(&mut bytes);
        let loaded = decode(&bytes).expect("still loads");
        assert_eq!(crate::land::section_of(loaded.player.position), 1);
        assert!(crate::land::at_border(loaded.player.position, 1));
        assert_eq!(loaded.inside, None);
        assert_eq!(loaded.quests.stars_earned, 2);
    }

    #[test]
    fn non_canonical_land_bytes_are_rejected() {
        let bytes = encode(&played_world());
        let plots = LAND_OFFSET + 8;
        let lap = plots + GARDEN_PLOTS * 9 + 8;
        let cases: [(usize, u8, &str); 6] = [
            (
                plots + 2 * 9,
                FLOWER_KINDS + 1,
                "a flower that does not exist",
            ),
            (plots + 1, 1, "an empty plot with a time"),
            (plots + 2 * 9 + 8, 0xff, "a flower planted in the future"),
            (lap, 2, "lap is not a bool"),
            (lap + 1, 4, "a fifth quarter"),
            (lap + 2, 2, "going round both ways"),
        ];
        for (index, value, case) in cases {
            let mut corrupt = bytes;
            corrupt[index] = value;
            reseal(&mut corrupt);
            assert!(
                matches!(decode(&corrupt), Err(DecodeError::Invalid(_))),
                "{case} accepted"
            );
        }
    }

    #[test]
    fn version_5_saves_load_with_their_items_and_no_village() {
        let world = played_world_before_shops();
        let loaded = decode(&encode_v5(&world)).expect("version 5 still loads");
        assert_eq!(loaded.state_hash(), world.state_hash());
        assert_eq!(loaded.gear, world.gear);
        assert!(loaded.player.riding);
        assert_eq!(loaded.home, Home::new());
        assert_eq!(loaded.inside, None);
    }

    #[test]
    fn version_4_saves_load_on_foot_with_the_first_items_in_the_bag() {
        let world = played_world();
        let loaded = decode(&encode_v4(&world)).expect("version 4 still loads");
        assert_eq!(loaded.player.position, world.player.position);
        assert_eq!(loaded.player.facing, world.player.facing);
        assert_eq!(loaded.quests, world.quests);
        assert_eq!(loaded.gear, Gear::before_shops());
        assert!(!loaded.player.riding);
        assert_eq!(loaded.player.ride_speed_mu_per_tick, 0);
        let resaved = decode(&encode(&loaded)).expect("valid save");
        assert_eq!(resaved.state_hash(), loaded.state_hash());
    }

    #[test]
    fn non_canonical_gear_bytes_are_rejected() {
        let world = played_world();
        let bytes = encode(&world);
        let gear = GEAR_OFFSET;
        let (outfit, vehicle, riding) = (gear + 8, gear + 10, gear + 11);
        let cases: [(usize, u8, &str); 5] = [
            (gear + 3, 0x40, "an item past the catalog"),
            (outfit, 7, "an accessory worn as an outfit"),
            (outfit, 31, "an outfit that does not exist"),
            (riding, 2, "riding is not a bool"),
            (vehicle, 3, "an outfit parked as a vehicle"),
        ];
        for (index, value, case) in cases {
            let mut corrupt = bytes;
            corrupt[index] = value;
            reseal(&mut corrupt);
            assert!(
                matches!(decode(&corrupt), Err(DecodeError::Invalid(_))),
                "{case} accepted"
            );
        }
        // No vehicle: its position and heading must be zeros.
        let mut on_foot = world;
        on_foot.player.riding = false;
        on_foot.player.ride_speed_mu_per_tick = 0;
        on_foot.gear.vehicle = None;
        on_foot.track.lap = None;
        let mut corrupt = encode(&on_foot);
        corrupt[gear + 16] = 1;
        reseal(&mut corrupt);
        assert!(matches!(decode(&corrupt), Err(DecodeError::Invalid(_))));
    }

    #[test]
    fn non_canonical_village_bytes_are_rejected() {
        let world = played_world();
        let bytes = encode(&world);
        let village = GEAR_OFFSET + GEAR_BYTES;
        let custom = village + 4;
        let happiness = custom + VEHICLES_COUNT * 2;
        let pet_position = happiness + PETS_COUNT;
        let home = pet_position + 24;
        let bed = id("cama_nuvem").0;
        let cases: [(usize, u8, &str); 11] = [
            (village, 6, "inside a house that does not exist"),
            (village + 1, id("bicicleta").0, "a bike walking as a pet"),
            (village + 1, id("coelhinho").0, "a pet she does not own"),
            (village + 2, id("bolsa_coracao").0, "a purse on the pet"),
            (village + 3, 100, "more treats than fit"),
            (custom, 6, "a paint that does not exist"),
            (custom + 1, 3, "upgraded past the limit"),
            (happiness, 101, "happier than possible"),
            (happiness + 1, 5, "a dog she does not own is happy"),
            (home + 1, 4, "furniture turned four quarters"),
            (home + 2, bed, "the same bed in two spots"),
        ];
        for (index, value, case) in cases {
            let mut corrupt = bytes;
            corrupt[index] = value;
            reseal(&mut corrupt);
            assert!(
                matches!(decode(&corrupt), Err(DecodeError::Invalid(_))),
                "{case} accepted"
            );
        }
        let mut not_hers = world;
        not_hers.gear.owned &= !id("patinete").bit_for_tests();
        not_hers.gear.vehicle_custom[1].paint = 1;
        assert!(
            not_hers.check().is_err(),
            "a scooter she does not own was painted"
        );
        // An empty spot must be all zeros, and so must no pet.
        let mut corrupt = bytes;
        corrupt[home + 3] = 1;
        reseal(&mut corrupt);
        assert!(matches!(decode(&corrupt), Err(DecodeError::Invalid(_))));
        let mut no_pet = world;
        no_pet.gear.pet = None;
        let mut corrupt = encode(&no_pet);
        corrupt[pet_position + 5] = 1;
        reseal(&mut corrupt);
        assert!(matches!(decode(&corrupt), Err(DecodeError::Invalid(_))));
    }

    #[test]
    fn version_2_saves_load_with_no_quests() {
        let world = played_world();
        let v3 = encode_v3(&world, 0, -100);
        // A version 2 save is the version 3 layout up to the quest log.
        let mut v2 = [0u8; SAVE_BYTES_V2];
        v2[..HEADER_BYTES + WORLD_BYTES_V3].copy_from_slice(&v3[..HEADER_BYTES + WORLD_BYTES_V3]);
        v2[4..6].copy_from_slice(&2u16.to_le_bytes());
        reseal(&mut v2);
        let loaded = decode(&v2).expect("version 2 still loads");
        assert_eq!(loaded.player.position, world.player.position);
        assert_eq!(loaded.distance_walked_mu, world.distance_walked_mu);
        assert_facing(&loaded, world.player.forward);
        assert!(loaded.quests.is_empty());
        assert_eq!(loaded.quests.coins, 0);
    }

    #[test]
    fn non_canonical_quest_bytes_are_rejected() {
        let bytes = encode(&played_world());
        let records = HEADER_BYTES + WORLD_BYTES + 8 + 4 + 4 + 1;
        let title_of_first = records + 4 + 2;
        let cases: [(usize, u8, &str); 4] = [
            (
                records + QUESTS_MAX * QUEST_RECORD_BYTES - 1,
                1,
                "unused record",
            ),
            (
                title_of_first + QUEST_TITLE_BYTES_MAX - 1,
                b'x',
                "title padding",
            ),
            (title_of_first, b' ', "untrimmed title"),
            (records + 4, 4, "four stars"),
        ];
        for (index, value, case) in cases {
            let mut corrupt = bytes;
            corrupt[index] = value;
            reseal(&mut corrupt);
            assert!(
                matches!(decode(&corrupt), Err(DecodeError::Invalid(_))),
                "{case} accepted"
            );
        }
    }

    #[test]
    fn version_1_saves_are_rejected() {
        let mut bytes = encode(&played_world());
        bytes[4..6].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(decode(&bytes), Err(DecodeError::Version));
    }

    #[test]
    fn every_single_bit_flip_is_rejected() {
        let bytes = encode(&played_world());
        for index in 0..SAVE_BYTES {
            for bit in 0..8 {
                let mut corrupt = bytes;
                corrupt[index] ^= 1 << bit;
                assert!(
                    decode(&corrupt).is_err(),
                    "flip at byte {index} bit {bit} accepted"
                );
            }
        }
    }

    #[test]
    fn wrong_length_is_rejected() {
        let bytes = encode(&played_world());
        assert_eq!(decode(&bytes[..SAVE_BYTES - 1]), Err(DecodeError::Length));
        assert_eq!(decode(&[]), Err(DecodeError::Length));
    }
}
