//! Save format: fixed size, little-endian, versioned, checksummed.
//!
//! Layout (version 5):
//!   magic "BBYG" | version u16 | tick u64 | prng u64
//!   | position x,y,z i32 | forward x,y,z i32
//!   | facing x,y,z i32 | altitude i32 | velocity_up i32 | grounded u8
//!   | distance_walked u64
//!   | coins u64 | quests_completed u32 | next_quest_id u32 | quest_count u8
//!   | QUESTS_MAX quest records: id u32 | stars u8 | title_length u8
//!     | title, zero-padded to QUEST_TITLE_BYTES_MAX
//!     (records past quest_count are all zeros)
//!   | owned u32 | outfit u8 | accessory u8 | vehicle u8 | riding u8
//!   | ride_speed i32 | vehicle position x,y,z i32 | vehicle heading x,y,z i32
//!   | distance_ridden u64
//!     (item ids, 0 for none; with no vehicle, its position and heading
//!     are zeros)
//!   | checksum u32
//!
//! The checksum is FNV-1a 32 over every byte before it. Every byte has one
//! valid value for a given world (unused records and padding must be zero),
//! so a save is the world's canonical encoding and its hash is the world's
//! state hash.
//!
//! Version 4 (before items) is the version 5 layout without the gear; it
//! still loads, with every item in the bag and nothing on.
//! Version 3 (before the camera could turn) stored facing as the stick
//! direction relative to the camera, `facing x,z i8`, in place of the
//! facing vector; it still loads, and the facing is turned into a vector.
//! Version 2 (before quests: the version 3 layout up to distance_walked,
//! then the checksum) still loads too, with an empty quest log. Version 1
//! (the gem arena) is rejected: those saves start a new game.

use crate::constants::{INPUT_AXIS_MAX, QUESTS_MAX, QUEST_TITLE_BYTES_MAX, SAVE_BYTES_MAX};
use crate::fixed::{normalize_wide, Vec3};
use crate::gear::{Gear, ItemId, Vehicle};
use crate::hash::fnv1a_32;
use crate::prng::Prng;
use crate::quest::{Quest, QuestId, QuestLog, QuestTitle, Stars};
use crate::world::{Player, World};

pub const SAVE_MAGIC: [u8; 4] = *b"BBYG";
pub const SAVE_VERSION: u16 = 5;
const HEADER_BYTES: usize = 4 + 2;
const WORLD_BYTES: usize = 8 + 8 + 12 + 12 + 12 + 4 + 4 + 1 + 8;
/// Versions 2 and 3 stored facing in 2 bytes instead of 12.
const WORLD_BYTES_V3: usize = WORLD_BYTES - 10;
const QUEST_RECORD_BYTES: usize = 4 + 1 + 1 + QUEST_TITLE_BYTES_MAX;
const QUEST_LOG_BYTES: usize = 8 + 4 + 4 + 1 + QUESTS_MAX * QUEST_RECORD_BYTES;
const GEAR_BYTES: usize = 4 + 1 + 1 + 1 + 1 + 4 + 12 + 12 + 8;
const CHECKSUM_BYTES: usize = 4;
pub const SAVE_BYTES: usize =
    HEADER_BYTES + WORLD_BYTES + QUEST_LOG_BYTES + GEAR_BYTES + CHECKSUM_BYTES;
const SAVE_BYTES_V4: usize = SAVE_BYTES - GEAR_BYTES;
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
    let (gear, riding, ride_speed_mu_per_tick, distance_ridden_mu) = if version == SAVE_VERSION {
        reader.gear()?
    } else {
        (Gear::starter(), false, 0, 0)
    };
    assert_eq!(reader.offset, bytes.len() - CHECKSUM_BYTES);

    let world = World {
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
            position_prev: position,
            forward_prev: forward,
            altitude_prev_mu: altitude_mu,
        },
        distance_walked_mu,
        quests,
        gear,
        distance_ridden_mu,
    };
    // A checksum only proves the bytes are the ones we wrote. Checking the
    // invariants too means not even a bug in an old build can load as a
    // world that later trips an assertion.
    world.check().map_err(DecodeError::Invalid)?;
    Ok(world)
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
        ))
    }

    /// The gear, whether she rides, her riding speed and distance ridden.
    /// Only the byte layout is checked here; `World::check` does the rest.
    fn gear(&mut self) -> Result<(Gear, bool, i32, u64), DecodeError> {
        let owned = self.u32();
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
        };
        Ok((gear, riding, ride_speed_mu_per_tick, distance_ridden_mu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::ONE;
    use crate::gear::{item_by_key, GearCommand};
    use crate::input::Input;
    use crate::quest::QuestCommand;

    fn played_world() -> World {
        let mut world = World::new(SEED);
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
        let id = |key| item_by_key(key).expect("in the catalog").id;
        for command in [
            GearCommand::Wear {
                item: id("jaqueta_rock"),
            },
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
    fn version_4_saves_load_on_foot_with_every_item_in_the_bag() {
        let world = played_world();
        let loaded = decode(&encode_v4(&world)).expect("version 4 still loads");
        assert_eq!(loaded.player.position, world.player.position);
        assert_eq!(loaded.player.facing, world.player.facing);
        assert_eq!(loaded.quests, world.quests);
        assert_eq!(loaded.gear, Gear::starter());
        assert!(!loaded.player.riding);
        assert_eq!(loaded.player.ride_speed_mu_per_tick, 0);
        let resaved = decode(&encode(&loaded)).expect("valid save");
        assert_eq!(resaved.state_hash(), loaded.state_hash());
    }

    #[test]
    fn non_canonical_gear_bytes_are_rejected() {
        let world = played_world();
        let bytes = encode(&world);
        let gear = SAVE_BYTES - CHECKSUM_BYTES - GEAR_BYTES;
        let (outfit, vehicle, riding) = (gear + 4, gear + 6, gear + 7);
        let cases: [(usize, u8, &str); 5] = [
            (gear + 1, 0x40, "an item past the catalog"),
            (outfit, 7, "an accessory worn as an outfit"),
            (outfit, 15, "an outfit that does not exist"),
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
        let mut corrupt = encode(&on_foot);
        corrupt[gear + 12] = 1;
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
