//! Every color the renderer adds to the models, in one place: a soft
//! pastel world, strawberry-milk ground under a blush sky, with plum (not
//! black) for outlines and shadows so nothing on screen is harsh. sRGB.
//! The models carry their own colors (xtask/src/*.rs); the page's colors
//! are in web/ui.css and follow the same pinks.

use babygame_core::constants::{FLOWER_KINDS, PAINTS_COUNT};
use macroquad::prelude::Color;

pub const SKY_TOP: Color = Color::new(0.93, 0.82, 0.95, 1.0);
pub const SKY_HORIZON: Color = Color::new(1.0, 0.89, 0.91, 1.0);

/// The ground's two tones, in big soft patches; the ground shader in
/// render.rs adds the fine detail.
pub const GROUND_LIGHT: [f32; 3] = [0.99, 0.79, 0.86];
pub const GROUND_DARK: [f32; 3] = [0.94, 0.64, 0.77];
/// Where the mountain's foot meets the plain.
pub const MEADOW: [f32; 3] = [0.96, 0.70, 0.81];
/// What closed land is faded toward: lavender haze.
pub const HAZE: [f32; 3] = [0.82, 0.78, 0.92];
pub const HAZE_AMOUNT: f32 = 0.6;
pub const ROCK: [f32; 3] = [0.80, 0.70, 0.80];
pub const SNOW: [f32; 3] = [1.0, 0.97, 1.0];
pub const DIRT: [f32; 3] = [0.88, 0.69, 0.60];
pub const DIRT_DARK: [f32; 3] = [0.70, 0.50, 0.48];
pub const RUNWAY: [f32; 3] = [0.60, 0.50, 0.64];
pub const RIBBON_PINK: [f32; 3] = [1.0, 0.55, 0.74];
pub const LINE_WHITE: [f32; 3] = [1.0, 0.98, 0.99];
pub const BEACON: [f32; 3] = [1.0, 0.52, 0.74];
pub const ARROW_HOME: Color = Color::new(0.92, 0.30, 0.56, 1.0);

/// The flowers, by kind: pink, lilac, white, yellow.
pub const FLOWERS: [Color; FLOWER_KINDS as usize] = [
    Color::new(1.0, 0.50, 0.74, 1.0),
    Color::new(0.76, 0.60, 1.0, 1.0),
    Color::new(1.0, 1.0, 1.0, 1.0),
    Color::new(1.0, 0.86, 0.36, 1.0),
];
pub const FLOWER_HEART: Color = Color::new(1.0, 0.90, 0.45, 1.0);
pub const STEM: Color = Color::new(0.42, 0.70, 0.46, 1.0);

/// The cartoon outline and the round shadows under everything.
pub const INK: Color = Color::new(0.27, 0.11, 0.22, 1.0);
pub const SHADOW: Color = Color::new(0.45, 0.14, 0.34, 0.20);

/// Inside a house, behind the room.
pub const ROOM_TOP: Color = Color::new(1.0, 0.92, 0.95, 1.0);
pub const ROOM_BOTTOM: Color = Color::new(0.97, 0.82, 0.89, 1.0);

/// The touch joystick: a soft white ring and a pink knob.
pub const JOYSTICK_RING: Color = Color::new(1.0, 1.0, 1.0, 0.75);
pub const JOYSTICK_KNOB: Color = Color::new(0.93, 0.36, 0.60, 0.6);

/// The vehicle paints, in the order of `babygame_core::gear::PAINTS`; the
/// first, "original", keeps the model's own colors. The menu's swatches
/// (`PAINT_NAMES` in web/babygame_inventory.js) show the same colors.
pub const PAINTS: [Option<[f32; 3]>; PAINTS_COUNT] = [
    None,
    Some([0.98, 0.22, 0.56]),
    Some([0.76, 0.62, 0.98]),
    Some([0.56, 0.92, 0.78]),
    Some([0.13, 0.12, 0.15]),
    Some([0.62, 0.80, 1.0]),
];
