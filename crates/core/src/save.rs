//! Save format: fixed size, little-endian, versioned, checksummed.
//!
//! Layout (version 2):
//!   magic "BBYG" | version u16 | tick u64 | prng u64
//!   | position x,y,z i32 | forward x,y,z i32
//!   | facing x,z i8 | altitude i32 | velocity_up i32 | grounded u8
//!   | distance_walked u64 | checksum u32
//!
//! The checksum is FNV-1a 32 over every byte before it.
//! Version 1 (the gem arena) is rejected: those saves start a new game.

use crate::constants::SAVE_BYTES_MAX;
use crate::fixed::Vec3;
use crate::hash::fnv1a_32;
use crate::prng::Prng;
use crate::world::{Player, World};

pub const SAVE_MAGIC: [u8; 4] = *b"BBYG";
pub const SAVE_VERSION: u16 = 2;
pub const SAVE_BYTES: usize = 4 + 2 + 8 + 8 + 12 + 12 + 2 + 4 + 4 + 1 + 8 + 4;
const _: () = assert!(SAVE_BYTES <= SAVE_BYTES_MAX);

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
    let checksum = fnv1a_32(&writer.buffer[..writer.length]);
    writer.bytes(&checksum.to_le_bytes());
    assert_eq!(writer.length, SAVE_BYTES);
    writer.buffer
}

pub fn decode(bytes: &[u8]) -> Result<World, DecodeError> {
    if bytes.len() != SAVE_BYTES {
        return Err(DecodeError::Length);
    }
    let (body, checksum) = bytes.split_at(SAVE_BYTES - 4);
    let mut reader = Reader { bytes, offset: 0 };
    if reader.array::<4>() != SAVE_MAGIC {
        return Err(DecodeError::Magic);
    }
    if u16::from_le_bytes(reader.array()) != SAVE_VERSION {
        return Err(DecodeError::Version);
    }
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
    assert_eq!(reader.offset, SAVE_BYTES - 4);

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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;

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
        world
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
