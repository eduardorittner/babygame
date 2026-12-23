//! Real-device implementations of the core's ports (except storage, which
//! has its own module). Floats are fine here: nothing in this file feeds the
//! simulation except through `Input`, which is integer and clamped.

use babygame_core::constants::{CAMERA_TURN_UNITS_PER_RADIAN, INPUT_AXIS_MAX};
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

/// A virtual joystick that appears wherever a thumb lands in the lower
/// half of the screen.
#[derive(Clone, Copy)]
pub struct Joystick {
    id: u64,
    pub origin: Vec2,
    pub current: Vec2,
}

/// How the camera frames her: purely visual, so it lives here and not in
/// the core. Which way the camera faces is in the core (`Player::forward`),
/// because it decides what "up on the stick" means; turning it goes
/// through `Input::turn`.
#[derive(Clone, Copy)]
pub struct View {
    /// Meters from her to the camera.
    pub distance: f32,
    /// Radians above the horizon the camera looks down from.
    pub pitch: f32,
}

impl View {
    // The starting view: about 11 m away and 54 degrees down, a high
    // bird's-eye view where she is small.
    const START: View = View {
        distance: 11.1,
        pitch: 0.95,
    };
    const DISTANCE_MIN: f32 = 4.0;
    const DISTANCE_MAX: f32 = 22.0;
    const PITCH_MIN: f32 = 0.3;
    const PITCH_MAX: f32 = 1.45;

    fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(Self::DISTANCE_MIN, Self::DISTANCE_MAX);
    }

    fn tilt(&mut self, radians: f32) {
        self.pitch = (self.pitch + radians).clamp(Self::PITCH_MIN, Self::PITCH_MAX);
    }
}

/// A finger on the top half of the screen, which moves the camera.
struct CameraTouch {
    id: u64,
    start: Vec2,
    current: Vec2,
    /// Movement since the last frame.
    delta: Vec2,
    start_time: f64,
    /// Moved too far to count as a tap.
    dragged: bool,
}

/// A touch shorter and smaller than this on the top half is a tap: a jump.
const TAP_SECONDS: f64 = 0.3;
const TAP_SLOP_POINTS: f32 = 12.0;
/// A drag across the whole width of the screen turns the camera half way
/// around; one down the whole height tilts it by this many radians.
const DRAG_TURN_RADIANS_PER_WIDTH: f32 = std::f32::consts::PI;
const DRAG_TILT_RADIANS_PER_HEIGHT: f32 = 1.4;
/// Q and E turn the camera this fast.
const KEY_TURN_RADIANS_PER_SECOND: f32 = 2.0;
/// One step of the mouse wheel zooms by this factor.
const WHEEL_ZOOM: f32 = 1.1;

/// Keyboard (arrows / WASD + space, Q / E to turn, F to get on or off a
/// vehicle, mouse drag and wheel for the camera) and touch: the lower half of the screen is a joystick, the
/// top half moves the camera (drag to turn and tilt, pinch to zoom), and a
/// tap on the top half, or a second finger on the lower half, jumps.
pub struct DeviceInput {
    joystick: Option<Joystick>,
    /// Lower-half touches already counted as a jump, so holding a finger
    /// down does not jump again on every frame.
    jump_touches: Vec<u64>,
    camera_touches: Vec<CameraTouch>,
    /// Finger spread at the last frame of a pinch.
    pinch_last: Option<f32>,
    /// Camera turn not yet sent to the core, in `Input::turn` units. Keeps
    /// the fractions, so slow drags turn too.
    turn_unsent: f32,
    mouse_last: Option<Vec2>,
    view: View,
    /// The mount button was tapped since the last poll.
    mount_requested: bool,
}

impl DeviceInput {
    pub fn new() -> DeviceInput {
        // Touches arrive as touches; without this they also arrive as mouse
        // events, and a drag would turn the camera twice.
        simulate_mouse_with_touch(false);
        DeviceInput {
            joystick: None,
            jump_touches: Vec::new(),
            camera_touches: Vec::new(),
            pinch_last: None,
            turn_unsent: 0.0,
            mouse_last: None,
            view: View::START,
            mount_requested: false,
        }
    }

    /// Forgets every touch, as if all fingers lifted. Touches that end over
    /// the menu never reach the canvas, so they would otherwise stay held.
    pub fn release(&mut self) {
        self.joystick = None;
        self.jump_touches.clear();
        self.camera_touches.clear();
        self.pinch_last = None;
        self.mouse_last = None;
    }

    /// Gets on or off a vehicle at the next poll (the menu's button).
    pub fn request_mount(&mut self) {
        self.mount_requested = true;
    }

    pub fn joystick(&self) -> Option<Joystick> {
        self.joystick
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn joystick_radius() -> f32 {
        screen_width().min(screen_height()) * 0.12
    }

    /// Returns true if a new tap asked for a jump.
    fn poll_touches(&mut self) -> bool {
        let mut jump = false;
        let now = get_time();
        for touch in &mut self.camera_touches {
            touch.delta = Vec2::ZERO;
        }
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
            if self.jump_touches.contains(&touch.id) {
                if ended {
                    self.jump_touches.retain(|&id| id != touch.id);
                }
                continue;
            }
            if let Some(index) = self.camera_touches.iter().position(|t| t.id == touch.id) {
                let camera = &mut self.camera_touches[index];
                camera.delta += position - camera.current;
                camera.current = position;
                camera.dragged |= camera.start.distance(position) > TAP_SLOP_POINTS;
                if ended {
                    jump |= !camera.dragged && now - camera.start_time < TAP_SECONDS;
                    self.camera_touches.remove(index);
                }
                continue;
            }
            // A touch we have not seen yet. Its first phase may already be
            // Moved or Ended if it began and changed within one frame.
            let lower_half = position.y >= screen_height() * 0.5;
            if lower_half {
                if self.joystick.is_none() && !ended {
                    self.joystick = Some(Joystick {
                        id: touch.id,
                        origin: position,
                        current: position,
                    });
                    continue;
                }
                jump = true;
                if !ended {
                    self.jump_touches.push(touch.id);
                }
                continue;
            }
            if ended {
                // Began and ended within one frame: a quick tap.
                jump = true;
                continue;
            }
            self.camera_touches.push(CameraTouch {
                id: touch.id,
                start: position,
                current: position,
                delta: Vec2::ZERO,
                start_time: now,
                dragged: false,
            });
        }
        self.camera_gesture();
        jump
    }

    /// One finger on the top half turns and tilts; two pinch to zoom.
    fn camera_gesture(&mut self) {
        match self.camera_touches.as_mut_slice() {
            [one] => {
                self.pinch_last = None;
                let delta = one.delta;
                self.drag_camera(delta);
            }
            [a, b, ..] => {
                // A pinch is never a tap.
                a.dragged = true;
                b.dragged = true;
                let spread = a.current.distance(b.current).max(1.0);
                if let Some(last) = self.pinch_last {
                    // Fingers apart: closer to her.
                    self.view.zoom(last / spread);
                }
                self.pinch_last = Some(spread);
            }
            [] => self.pinch_last = None,
        }
    }

    fn drag_camera(&mut self, delta: Vec2) {
        // Grab the world: dragging right swings the view to the left, and
        // dragging down lifts the camera to look down on her.
        let radians = -delta.x / screen_width() * DRAG_TURN_RADIANS_PER_WIDTH;
        self.turn_unsent += radians * CAMERA_TURN_UNITS_PER_RADIAN as f32;
        self.view
            .tilt(delta.y / screen_height() * DRAG_TILT_RADIANS_PER_HEIGHT);
    }

    /// Mouse and keys for the camera, on a computer.
    fn poll_desk_camera(&mut self) {
        let mouse = Vec2::from(mouse_position());
        if is_mouse_button_down(MouseButton::Left) {
            if let Some(last) = self.mouse_last {
                self.drag_camera(mouse - last);
            }
            self.mouse_last = Some(mouse);
        } else {
            self.mouse_last = None;
        }
        let (_, wheel) = mouse_wheel();
        if wheel != 0.0 {
            self.view.zoom(if wheel > 0.0 {
                1.0 / WHEEL_ZOOM
            } else {
                WHEEL_ZOOM
            });
        }
        let turn = KEY_TURN_RADIANS_PER_SECOND * get_frame_time();
        if is_key_down(KeyCode::Q) {
            self.turn_unsent -= turn * CAMERA_TURN_UNITS_PER_RADIAN as f32;
        }
        if is_key_down(KeyCode::E) {
            self.turn_unsent += turn * CAMERA_TURN_UNITS_PER_RADIAN as f32;
        }
    }

    /// The whole units of turn to send now; the fraction waits.
    fn take_turn(&mut self) -> i32 {
        let max = f32::from(INPUT_AXIS_MAX);
        let turn = self.turn_unsent.trunc().clamp(-max, max);
        self.turn_unsent -= turn;
        turn as i32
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
        self.poll_desk_camera();
        let jump_key = is_key_pressed(KeyCode::Space);
        // The camera looks toward -z, so "up" on the screen is -z.
        let (x, z) = self.joystick_axes().unwrap_or_else(keyboard_axes);
        let turn = self.take_turn();
        let mount = std::mem::take(&mut self.mount_requested) || is_key_pressed(KeyCode::F);
        Input::clamped(x, z, turn, jump_touch || jump_key, mount)
    }
}
