//! Deterministic core of babygame.
//!
//! The core is a pure state machine: the same seed and the same inputs always
//! produce the same world, byte for byte, on every target (native, wasm32).
//! That is what lets us test the game on a laptop and trust the build that
//! runs in Safari.
//!
//! Rules that keep it that way:
//! - No floats. Distances are integer milliunits (`_mu`), directions are
//!   fixed-point unit vectors (`constants::ONE` = 1.0), time is integer
//!   ticks or microseconds (`_us`). Float math can differ across platforms
//!   (fused multiply-add, libm `sin`/`cos`, NaN bit patterns).
//! - No hidden inputs. Time, randomness, input and storage cross into the core
//!   only through the traits in [`ports`]. The platform shell implements them
//!   with real devices; the tests implement them with simulations.
//! - No dependencies, no `HashMap` (random seeds), no threads, no allocation
//!   in the tick path. Fixed-size arrays with explicit limits instead.
//! - Assertions guard programmer errors and stay on in release builds.
//!   Bad data from outside (a corrupt save) is an operating error: it is
//!   returned as a `Result`, never asserted.

#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

pub mod constants;
pub mod driver;
pub mod fixed;
pub mod gear;
pub mod hash;
pub mod input;
pub mod land;
pub mod math;
pub mod ports;
pub mod prng;
pub mod quest;
pub mod save;
pub mod village;
pub mod world;

pub use driver::{BootOutcome, Driver, Frame};
pub use fixed::Vec3;
pub use gear::{GearCommand, GearError, GearOutcome, ItemId, ItemKind};
pub use input::Input;
pub use ports::{Clock, Entropy, InputSource, Storage, StorageError};
pub use prng::Prng;
pub use quest::{QuestCommand, QuestError, QuestId, QuestOutcome, QuestTitle, Stars};
pub use village::{HouseId, VillageCommand, VillageError, VillageOutcome};
pub use world::{Flight, TickEvents, World};
