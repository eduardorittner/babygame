//! Real-device implementations of the core's ports (except storage, which
//! has its own module). Floats are fine here: nothing in this file feeds the
//! simulation except through `Input`, which is integer and clamped.

use babygame_core::{Clock, Entropy, Input, InputSource};
use macroquad::prelude::*;

pub struct DeviceClock;

impl Clock for DeviceClock {
    fn now_us(&mut self) -> u64 {
        (get_time() * 1_000_000.0) as u64
    }
}

pub struct DeviceEntropy;

impl Entropy for DeviceEntropy {
    fn seed(&mut self) -> u64 {
        // Wall-clock time is enough entropy for "which gems appear where".
        let now = macroquad::miniquad::date::now();
        now.to_bits() ^ 0x9e37_79b9_7f4a_7c15
    }
}

/// A virtual joystick that appears wherever the left thumb lands.
#[derive(Clone, Copy)]
pub struct Joystick {
    id: u64,
    pub origin: Vec2,
    pub current: Vec2,
}

/// Keyboard (arrows / WASD + space) and touch (left half: joystick, any
/// other tap: jump).
pub struct DeviceInput {
    joystick: Option<Joystick>,
    /// Touches already counted as a jump, so holding a finger down does not
    /// jump again on every frame.
    touches_seen: Vec<u64>,
}

impl DeviceInput {
    pub fn new() -> DeviceInput {
        DeviceInput {
            joystick: None,
            touches_seen: Vec::new(),
        }
    }

    /// Forgets every touch, as if all fingers lifted. Touches that end over
    /// the menu never reach the canvas, so they would otherwise stay held.
    pub fn release(&mut self) {
        self.joystick = None;
        self.touches_seen.clear();
    }

    pub fn joystick(&self) -> Option<Joystick> {
        self.joystick
    }

    pub fn joystick_radius() -> f32 {
        screen_width().min(screen_height()) * 0.12
    }

    /// Returns true if a new tap asked for a jump.
    fn poll_touches(&mut self) -> bool {
        let mut jump = false;
        // Touch positions arrive in physical pixels; the screen size and
        // all drawing use logical points.
        let dpi_scale = screen_dpi_scale();
        for touch in touches() {
            let position = touch.position / dpi_scale;
            let ended = matches!(touch.phase, TouchPhase::Ended | TouchPhase::Cancelled);
            if let Some(stick) = &mut self.joystick {
                if stick.id == touch.id {
                    if ended {
                        self.joystick = None;
                    } else {
                        stick.current = position;
                    }
                    continue;
                }
            }
            if self.touches_seen.contains(&touch.id) {
                if ended {
                    self.touches_seen.retain(|&id| id != touch.id);
                }
                continue;
            }
            // A touch we have not seen yet. Its first phase may already be
            // Moved or Ended if it began and changed within one frame.
            let left_half = position.x < screen_width() * 0.5;
            if left_half && !ended && self.joystick.is_none() {
                self.joystick = Some(Joystick {
                    id: touch.id,
                    origin: position,
                    current: position,
                });
                continue;
            }
            jump = true;
            if !ended {
                self.touches_seen.push(touch.id);
            }
        }
        jump
    }

    fn joystick_axes(&self) -> Option<(i32, i32)> {
        let stick = self.joystick?;
        let delta = (stick.current - stick.origin) / Self::joystick_radius();
        Some(((delta.x * 100.0) as i32, (delta.y * 100.0) as i32))
    }
}

fn keyboard_axes() -> (i32, i32) {
    let held = |keys: &[KeyCode]| keys.iter().any(|&key| is_key_down(key));
    let mut x = 0;
    let mut z = 0;
    if held(&[KeyCode::Left, KeyCode::A]) {
        x -= 100;
    }
    if held(&[KeyCode::Right, KeyCode::D]) {
        x += 100;
    }
    if held(&[KeyCode::Up, KeyCode::W]) {
        z -= 100;
    }
    if held(&[KeyCode::Down, KeyCode::S]) {
        z += 100;
    }
    (x, z)
}

impl InputSource for DeviceInput {
    fn poll(&mut self) -> Input {
        let jump_touch = self.poll_touches();
        let jump_key = is_key_pressed(KeyCode::Space);
        // The camera looks toward -z, so "up" on the screen is -z.
        let (x, z) = self.joystick_axes().unwrap_or_else(keyboard_axes);
        Input::clamped(x, z, jump_touch || jump_key)
    }
}
