//! Draws the world. Read-only: nothing here can change the simulation.

use babygame_core::constants::*;
use babygame_core::{BootOutcome, Driver, Frame, World};
use macroquad::prelude::*;

use crate::platform::DeviceInput;

const SKY: Color = Color::new(0.98, 0.89, 0.93, 1.0);
const GROUND: Color = Color::new(0.74, 0.90, 0.78, 1.0);
const GROUND_LINES: Color = Color::new(0.64, 0.82, 0.69, 1.0);
const WALL: Color = Color::new(0.93, 0.76, 0.84, 1.0);
const PLAYER: Color = Color::new(0.96, 0.42, 0.62, 1.0);
const PLAYER_EDGE: Color = Color::new(0.55, 0.16, 0.32, 1.0);
const GEM: Color = Color::new(1.0, 0.80, 0.25, 1.0);
const SHADOW: Color = Color::new(0.0, 0.0, 0.0, 0.18);
const TEXT: Color = Color::new(0.35, 0.16, 0.27, 1.0);

/// Milliunits to world units.
fn units(mu: i32) -> f32 {
    mu as f32 / 1000.0
}

fn position(v: babygame_core::Vec3) -> Vec3 {
    vec3(units(v.x), units(v.y), units(v.z))
}

pub fn draw(driver: &Driver, frame: &Frame, input: &DeviceInput) {
    let world = driver.world();
    // Interpolate between the last two ticks so motion is smooth at any
    // refresh rate (60 Hz, 120 Hz ProMotion), not just at the tick rate.
    let alpha = frame.alpha_permille as f32 / 1000.0;
    let player = position(world.player.position_prev).lerp(position(world.player.position), alpha);

    clear_background(SKY);
    set_camera(&Camera3D {
        position: player + vec3(0.0, 9.0, 10.0),
        target: player + vec3(0.0, 0.5, 0.0),
        up: vec3(0.0, 1.0, 0.0),
        ..Default::default()
    });
    draw_arena();
    draw_gems(world);
    draw_player(player);

    set_default_camera();
    draw_hud(driver, input);
}

fn draw_arena() {
    let half = units(ARENA_HALF_MU);
    draw_plane(vec3(0.0, 0.0, 0.0), vec2(half, half), None, GROUND);
    let lines = (half as i32) * 2;
    for index in 0..=lines {
        let offset = -half + index as f32;
        draw_line_3d(
            vec3(offset, 0.01, -half),
            vec3(offset, 0.01, half),
            GROUND_LINES,
        );
        draw_line_3d(
            vec3(-half, 0.01, offset),
            vec3(half, 0.01, offset),
            GROUND_LINES,
        );
    }
    let height = 0.6;
    let thickness = 0.4;
    let span = half * 2.0 + thickness * 2.0;
    let edge = half + thickness / 2.0;
    for (center, size) in [
        (
            vec3(0.0, height / 2.0, -edge),
            vec3(span, height, thickness),
        ),
        (vec3(0.0, height / 2.0, edge), vec3(span, height, thickness)),
        (
            vec3(-edge, height / 2.0, 0.0),
            vec3(thickness, height, span),
        ),
        (vec3(edge, height / 2.0, 0.0), vec3(thickness, height, span)),
    ] {
        draw_cube(center, size, None, WALL);
    }
}

fn draw_shadow(at: Vec3, radius: f32) {
    draw_cylinder(vec3(at.x, 0.02, at.z), radius, radius, 0.01, None, SHADOW);
}

fn draw_gems(world: &World) {
    let time = get_time() as f32;
    let radius = units(GEM_RADIUS_MU);
    for (index, gem) in world.gems.iter().enumerate() {
        let bob = (time * 2.5 + index as f32).sin() * 0.15;
        let center = vec3(units(gem.x), 0.9 + bob, units(gem.z));
        draw_shadow(center, radius * 0.8);
        draw_sphere(center, radius, None, GEM);
    }
}

fn draw_player(at: Vec3) {
    let size = units(PLAYER_RADIUS_MU) * 2.0;
    // The shadow shrinks as the player rises: the only depth cue we need.
    let shadow_scale = (1.0 - at.y / 4.0).clamp(0.4, 1.0);
    draw_shadow(at, size * 0.6 * shadow_scale);
    let center = at + vec3(0.0, size / 2.0, 0.0);
    draw_cube(center, Vec3::splat(size), None, PLAYER);
    draw_cube_wires(center, Vec3::splat(size), PLAYER_EDGE);
}

fn draw_hud(driver: &Driver, input: &DeviceInput) {
    let world = driver.world();
    let font_size = (screen_height() * 0.06).max(20.0);
    let margin = font_size * 0.6;
    draw_text(
        format!("gems {}", world.gems_collected),
        margin,
        margin + font_size * 0.6,
        font_size,
        TEXT,
    );

    let note = match driver.boot_outcome() {
        BootOutcome::SaveRejected(_) => Some("the save was damaged, so this is a new game"),
        BootOutcome::StorageFailed => Some("progress cannot be saved on this browser"),
        BootOutcome::NewGame | BootOutcome::Loaded => None,
    };
    let note_ticks = u64::from(TICKS_PER_SECOND) * 5;
    if let (Some(note), true) = (note, world.tick < note_ticks) {
        draw_text(
            note,
            margin,
            margin + font_size * 1.6,
            font_size * 0.5,
            TEXT,
        );
    }

    if let Some(stick) = input.joystick() {
        let radius = DeviceInput::joystick_radius();
        let knob = stick.origin + (stick.current - stick.origin).clamp_length_max(radius);
        draw_circle_lines(stick.origin.x, stick.origin.y, radius, 3.0, TEXT);
        draw_circle(knob.x, knob.y, radius * 0.35, Color { a: 0.5, ..PLAYER });
    }
}
