//! Save format: fixed size, little-endian, versioned, checksummed.
//!
//! Layout (version 1):
//!   magic "BBYG" | version u16 | tick u64 | prng u64
//!   | player x,y,z i32 | velocity_y i32 | grounded u8
//!   | GEMS_COUNT x (x i32, z i32) | gems_collected u32 | checksum u32
//!
//! The checksum is FNV-1a 32 over every byte before it.

use crate::constants::{GEMS_COUNT, SAVE_BYTES_MAX};
use crate::hash::fnv1a_32;
use crate::prng::Prng;
use crate::world::{Gem, Player, Vec3, World};

pub const SAVE_MAGIC: [u8; 4] = *b"BBYG";
pub const SAVE_VERSION: u16 = 1;
pub const SAVE_BYTES: usize = 4 + 2 + 8 + 8 + 12 + 4 + 1 + GEMS_COUNT * 8 + 4 + 4;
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
    writer.bytes(&SAVE_MAGIC);
    writer.bytes(&SAVE_VERSION.to_le_bytes());
    writer.bytes(&world.tick.to_le_bytes());
    writer.bytes(&world.prng.state().to_le_bytes());
    let player = &world.player;
    writer.bytes(&player.position.x.to_le_bytes());
    writer.bytes(&player.position.y.to_le_bytes());
    writer.bytes(&player.position.z.to_le_bytes());
    writer.bytes(&player.velocity_y_mu_per_tick.to_le_bytes());
    writer.bytes(&[u8::from(player.grounded)]);
    for gem in &world.gems {
        writer.bytes(&gem.x.to_le_bytes());
        writer.bytes(&gem.z.to_le_bytes());
    }
    writer.bytes(&world.gems_collected.to_le_bytes());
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
    let position = Vec3 {
        x: reader.i32(),
        y: reader.i32(),
        z: reader.i32(),
    };
    let velocity_y_mu_per_tick = reader.i32();
    let grounded = match reader.array::<1>()[0] {
        0 => false,
        1 => true,
        _ => return Err(DecodeError::Invalid("grounded is not a bool")),
    };
    let mut gems = [Gem::default(); GEMS_COUNT];
    for gem in &mut gems {
        *gem = Gem {
            x: reader.i32(),
            z: reader.i32(),
        };
    }
    let gems_collected = u32::from_le_bytes(reader.array());
    assert_eq!(reader.offset, SAVE_BYTES - 4);

    let world = World {
        tick,
        prng,
        player: Player {
            position,
            position_prev: position,
            velocity_y_mu_per_tick,
            grounded,
        },
        gems,
        gems_collected,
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
        assert_eq!(decoded.gems, world.gems);
        assert_eq!(decoded.prng, world.prng);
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
