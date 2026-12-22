//! Save format: fixed size, little-endian, versioned, checksummed.
//!
//! Layout (version 3):
//!   magic "BBYG" | version u16 | tick u64 | prng u64
//!   | position x,y,z i32 | forward x,y,z i32
//!   | facing x,z i8 | altitude i32 | velocity_up i32 | grounded u8
//!   | distance_walked u64
//!   | coins u64 | quests_completed u32 | next_quest_id u32 | quest_count u8
//!   | QUESTS_MAX quest records: id u32 | stars u8 | title_length u8
//!     | title, zero-padded to QUEST_TITLE_BYTES_MAX
//!     (records past quest_count are all zeros)
//!   | checksum u32
//!
//! The checksum is FNV-1a 32 over every byte before it. Every byte has one
//! valid value for a given world (unused records and padding must be zero),
//! so a save is the world's canonical encoding and its hash is the world's
//! state hash.
//!
//! Version 2 (before quests: the same layout up to distance_walked, then the
//! checksum) still loads, with an empty quest log. Version 1 (the gem arena)
//! is rejected: those saves start a new game.

use crate::constants::{QUESTS_MAX, QUEST_TITLE_BYTES_MAX, SAVE_BYTES_MAX};
use crate::fixed::Vec3;
use crate::hash::fnv1a_32;
use crate::prng::Prng;
use crate::quest::{Quest, QuestId, QuestLog, QuestTitle, Stars};
use crate::world::{Player, World};

pub const SAVE_MAGIC: [u8; 4] = *b"BBYG";
pub const SAVE_VERSION: u16 = 3;
const HEADER_BYTES: usize = 4 + 2;
const WORLD_BYTES: usize = 8 + 8 + 12 + 12 + 2 + 4 + 4 + 1 + 8;
const QUEST_RECORD_BYTES: usize = 4 + 1 + 1 + QUEST_TITLE_BYTES_MAX;
const QUEST_LOG_BYTES: usize = 8 + 4 + 4 + 1 + QUESTS_MAX * QUEST_RECORD_BYTES;
const CHECKSUM_BYTES: usize = 4;
pub const SAVE_BYTES: usize = HEADER_BYTES + WORLD_BYTES + QUEST_LOG_BYTES + CHECKSUM_BYTES;
const SAVE_BYTES_V2: usize = HEADER_BYTES + WORLD_BYTES + CHECKSUM_BYTES;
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
    writer.bytes(&[player.facing_x as u8, player.facing_z as u8]);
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
    let [facing_x, facing_z] = reader.array::<2>();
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
    assert_eq!(reader.offset, bytes.len() - CHECKSUM_BYTES);

    let world = World {
        tick,
        prng,
        player: Player {
            position,
            forward,
            facing_x: facing_x as i8,
            facing_z: facing_z as i8,
            altitude_mu,
            velocity_up_mu_per_tick,
            grounded,
            position_prev: position,
            forward_prev: forward,
            altitude_prev_mu: altitude_mu,
        },
        distance_walked_mu,
        quests,
    };
    // A checksum only proves the bytes are the ones we wrote. Checking the
    // invariants too means not even a bug in an old build can load as a
    // world that later trips an assertion.
    world.check().map_err(DecodeError::Invalid)?;
    Ok(world)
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    use crate::quest::QuestCommand;

    fn played_world() -> World {
        let mut world = World::new(SEED);
        for tick in 0..500u32 {
            let jump = tick % 97 == 0;
            world.tick(Input {
                move_x: 60,
                move_z: -40,
                jump,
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
        world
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
        let titles: Vec<&str> = decoded.quests.quests().map(|q| q.title.as_str()).collect();
        assert_eq!(titles, ["lavar a louça 🍽️", "laundry"]);
        assert_eq!(
            decoded.quests.coins,
            crate::constants::QUEST_REWARD_COINS[1]
        );
    }

    #[test]
    fn version_2_saves_load_with_no_quests() {
        let world = played_world();
        let v3 = encode(&world);
        // A version 2 save is the version 3 layout up to the quest log.
        let mut v2 = [0u8; SAVE_BYTES_V2];
        v2[..HEADER_BYTES + WORLD_BYTES].copy_from_slice(&v3[..HEADER_BYTES + WORLD_BYTES]);
        v2[4..6].copy_from_slice(&2u16.to_le_bytes());
        reseal(&mut v2);
        let loaded = decode(&v2).expect("version 2 still loads");
        assert_eq!(loaded.player.position, world.player.position);
        assert_eq!(loaded.distance_walked_mu, world.distance_walked_mu);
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
