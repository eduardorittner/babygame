//! The save slot. In the browser: `localStorage`, through a 30-line JS
//! plugin (`web/babygame_storage.js`). On desktop: a file next to the
//! binary's working directory, so `cargo run` keeps progress too.
//!
//! Creative mode, for play testing (`?criativo` in the address, or
//! `--criativo` on desktop), has its own slot: the real save is never
//! touched.

use babygame_core::constants::SAVE_BYTES_MAX;
use babygame_core::{Storage, StorageError};

pub struct DeviceStorage {
    creative: bool,
}

impl DeviceStorage {
    pub fn new() -> DeviceStorage {
        DeviceStorage {
            creative: imp::creative(),
        }
    }

    /// Whether this is creative mode's slot.
    pub fn is_creative(&self) -> bool {
        self.creative
    }
}

#[cfg(target_arch = "wasm32")]
mod imp {
    use super::*;

    // Without an explicit import module, the wasm linker treats these as
    // undefined symbols instead of imports supplied by JavaScript.
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// Returns the byte count, 0 if nothing is saved, -1 if storage is
        /// unavailable, -2 if what is stored is not a valid hex string.
        fn babygame_storage_read(pointer: *mut u8, capacity: u32) -> i32;
        /// Returns 0 on success, -1 if the browser refused the write.
        fn babygame_storage_write(pointer: *const u8, length: u32) -> i32;
        /// 1 in creative mode (`?criativo` in the address).
        fn babygame_storage_creative() -> u32;
    }

    /// gl.js compares this with the plugin's declared version at startup.
    #[no_mangle]
    pub extern "C" fn babygame_storage_crate_version() -> u32 {
        2
    }

    pub fn creative() -> bool {
        // SAFETY: no memory shared.
        unsafe { babygame_storage_creative() == 1 }
    }

    impl Storage for DeviceStorage {
        fn read(&mut self, buffer: &mut [u8; SAVE_BYTES_MAX]) -> Result<usize, StorageError> {
            // SAFETY: the JS side writes at most `capacity` bytes into the
            // buffer, which lives for the whole call.
            let result =
                unsafe { babygame_storage_read(buffer.as_mut_ptr(), SAVE_BYTES_MAX as u32) };
            match result {
                -1 => Err(StorageError::Unavailable),
                length if length < 0 || length as usize > SAVE_BYTES_MAX => {
                    Err(StorageError::Malformed)
                }
                length => Ok(length as usize),
            }
        }

        fn write(&mut self, bytes: &[u8]) -> Result<(), StorageError> {
            assert!(bytes.len() <= SAVE_BYTES_MAX);
            // SAFETY: the JS side only reads `length` bytes from `pointer`.
            let result = unsafe { babygame_storage_write(bytes.as_ptr(), bytes.len() as u32) };
            if result == 0 {
                Ok(())
            } else {
                Err(StorageError::Unavailable)
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use super::*;
    use std::io::ErrorKind;

    pub fn creative() -> bool {
        std::env::args().any(|argument| argument == "--criativo")
    }

    fn paths(creative: bool) -> (&'static str, &'static str) {
        if creative {
            ("babygame.criativo.save", "babygame.criativo.save.tmp")
        } else {
            ("babygame.save", "babygame.save.tmp")
        }
    }

    impl Storage for DeviceStorage {
        fn read(&mut self, buffer: &mut [u8; SAVE_BYTES_MAX]) -> Result<usize, StorageError> {
            let (path, _) = paths(self.creative);
            match std::fs::read(path) {
                Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
                Err(_) => Err(StorageError::Unavailable),
                Ok(bytes) if bytes.len() > SAVE_BYTES_MAX => Err(StorageError::Malformed),
                Ok(bytes) => {
                    buffer[..bytes.len()].copy_from_slice(&bytes);
                    Ok(bytes.len())
                }
            }
        }

        /// Write to a temporary file, then rename: a crash mid-write leaves
        /// the previous save intact instead of a torn one.
        fn write(&mut self, bytes: &[u8]) -> Result<(), StorageError> {
            let (path, temporary) = paths(self.creative);
            std::fs::write(temporary, bytes).map_err(|_| StorageError::Unavailable)?;
            std::fs::rename(temporary, path).map_err(|_| StorageError::Unavailable)
        }
    }
}
