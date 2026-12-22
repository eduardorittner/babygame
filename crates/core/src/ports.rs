//! The only doors through which non-determinism enters the core.
//!
//! The platform shell implements these with real devices (macroquad clock,
//! touch screen, `localStorage`). The tests implement them with simulations
//! that are themselves seeded, so a failing run can be replayed exactly.

use crate::constants::SAVE_BYTES_MAX;
use crate::input::Input;

/// Wall-clock time. Need not be monotonic: the driver tolerates clocks that
/// jump backward (it treats that as zero elapsed time) or far forward.
pub trait Clock {
    fn now_us(&mut self) -> u64;
}

/// Where a brand-new game gets its seed. Called once, at boot, only when
/// there is no valid save.
pub trait Entropy {
    fn seed(&mut self) -> u64;
}

/// The player's intent since the previous poll. Polled once per frame.
pub trait InputSource {
    fn poll(&mut self) -> Input;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    /// The device refused (quota, private mode, permissions).
    Unavailable,
    /// Something was stored but could not be read back as bytes.
    Malformed,
}

/// Persistent bytes. Storage may fail at any time; the core never assumes a
/// write succeeded and never trusts what it reads (see `save::decode`).
pub trait Storage {
    /// Reads the saved bytes into `buffer` and returns how many there are.
    /// `Ok(0)` means nothing has been saved yet.
    fn read(&mut self, buffer: &mut [u8; SAVE_BYTES_MAX]) -> Result<usize, StorageError>;
    fn write(&mut self, bytes: &[u8]) -> Result<(), StorageError>;
}
