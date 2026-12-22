//! Draws the world. Read-only: nothing here can change the simulation, so
//! floats and wall-clock animation are fine.

use babygame_core::constants::*;
use babygame_core::{BootOutcome, Driver, Frame, World};
use macroquad::models::Vertex;
use macroquad::prelude::*;

use crate::platform::DeviceInput;

const SKY: Color = Color::new(0.80, 0.88, 0.98, 1.0);
const GRASS_LIGHT: [f32; 3] = [0.70, 0.90, 0.56];
const GRASS_DARK: [f32; 3] = [0.42, 0.72, 0.46];
const BODY: [f32; 3] = [0.96, 0.45, 0.64];
const LIMB: [f32; 3] = [0.85, 0.33, 0.52];
const SKIN: [f32; 3] = [1.0, 0.85, 0.74];
const EYE: [f32; 3] = [0.15, 0.10, 0.15];
const SHADOW: Color = Color::new(0.0, 0.0, 0.0, 0.22);
const TEXT: Color = Color::new(0.20, 0.16, 0.30, 1.0);

/// The planet is lit from a fixed direction in world space, gently, so
/// walking around it goes from day to a soft dusk and back.
const SUN: Vec3 = Vec3::new(0.45, 0.8, 0.4);
const PLANET_AMBIENT: f32 = 0.78;
/// The character is lit from just behind the camera, so it always reads
/// clearly whichever side of the planet it is on.
const CHARACTER_AMBIENT: f32 = 0.6;

/// macroquad clamps a draw call at 5000 indices; each chunk stays under.
const PLANET_RINGS: usize = 56;
const PLANET_SEGMENTS: usize = 112;
const PLANET_RINGS_PER_CHUNK: usize = 6;
const _: () = assert!(PLANET_RINGS_PER_CHUNK * PLANET_SEGMENTS * 6 < 5000);

/// Built once at startup.
pub struct Scene {
    planet: Vec<Mesh>,
}

/// Animation state that only exists on screen.
#[derive(Default)]
pub struct Animation {
    swing: f32,
}

fn shade(base: [f32; 3], normal: Vec3, light_direction: Vec3, ambient: f32) -> Color {
    let light = ambient + (1.0 - ambient) * normal.dot(light_direction).max(0.0);
    Color::new(base[0] * light, base[1] * light, base[2] * light, 1.0)
}

fn units(mu: i32) -> f32 {
    mu as f32 / 1000.0
}

fn direction(v: babygame_core::Vec3) -> Vec3 {
    vec3(v.x as f32, v.y as f32, v.z as f32) / ONE as f32
}

impl Scene {
    pub fn new() -> Scene {
        let mut planet = Vec::new();
        let mut ring = 0;
        while ring < PLANET_RINGS {
            let rings = PLANET_RINGS_PER_CHUNK.min(PLANET_RINGS - ring);
            planet.push(planet_chunk(ring, rings));
            ring += rings;
        }
        Scene { planet }
    }
}

/// Rings `first..first + count` of a UV sphere, colored with soft patches
/// so movement is visible, and lit once here (the planet never moves).
fn planet_chunk(first: usize, count: usize) -> Mesh {
    let radius = units(PLANET_RADIUS_MU);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for ring in first..=first + count {
        let polar = std::f32::consts::PI * ring as f32 / PLANET_RINGS as f32;
        for segment in 0..=PLANET_SEGMENTS {
            let azimuth = std::f32::consts::TAU * segment as f32 / PLANET_SEGMENTS as f32;
            let normal = vec3(
                polar.sin() * azimuth.cos(),
                polar.cos(),
                polar.sin() * azimuth.sin(),
            );
            // Overlapping waves make irregular patches a few meters across:
            // enough texture to feel the ground moving underfoot.
            let waves = (normal.x * 22.0 + 1.3).sin() * (normal.y * 18.0 + 0.7).sin()
                + (normal.z * 26.0 + 2.1).sin() * (normal.x * 14.0 - 0.4).sin()
                + (normal.y * 30.0 - 1.1).sin() * (normal.z * 16.0 + 0.9).sin();
            let patch = if waves > 0.0 {
                1.0
            } else {
                (1.0 + waves).max(0.0) * 0.35
            };
            let base = [0, 1, 2].map(|i| GRASS_DARK[i] + (GRASS_LIGHT[i] - GRASS_DARK[i]) * patch);
            vertices.push(Vertex::new2(
                normal * radius,
                Vec2::ZERO,
                shade(base, normal, SUN.normalize(), PLANET_AMBIENT),
            ));
        }
    }
    let stride = (PLANET_SEGMENTS + 1) as u16;
    for ring in 0..count as u16 {
        for segment in 0..PLANET_SEGMENTS as u16 {
            let a = ring * stride + segment;
            let b = a + stride;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// The player's frame in world space: where the feet are and which ways are
/// up, camera-forward and camera-right.
struct Frame3 {
    feet: Vec3,
    up: Vec3,
    forward: Vec3,
    right: Vec3,
}

fn player_frame(world: &World, alpha: f32) -> Frame3 {
    let player = &world.player;
    let up = direction(player.position_prev)
        .lerp(direction(player.position), alpha)
        .normalize();
    let forward_raw = direction(player.forward_prev).lerp(direction(player.forward), alpha);
    let forward = (forward_raw - up * forward_raw.dot(up)).normalize();
    let altitude = units(player.altitude_prev_mu)
        + (units(player.altitude_mu) - units(player.altitude_prev_mu)) * alpha;
    let feet = up * (units(PLANET_RADIUS_MU) + altitude);
    Frame3 {
        feet,
        up,
        forward,
        right: forward.cross(up),
    }
}

pub fn draw(
    scene: &Scene,
    animation: &mut Animation,
    driver: &Driver,
    frame: &Frame,
    input: &DeviceInput,
) {
    let world = driver.world();
    // Interpolate between the last two ticks so motion is smooth at any
    // refresh rate (60 Hz, 120 Hz ProMotion), not just at the tick rate.
    let alpha = frame.alpha_permille as f32 / 1000.0;
    let view = player_frame(world, alpha);

    clear_background(SKY);
    set_camera(&Camera3D {
        position: view.feet + view.up * 3.4 - view.forward * 6.0,
        target: view.feet + view.up * 1.0 + view.forward * 2.0,
        up: view.up,
        ..Default::default()
    });
    for chunk in &scene.planet {
        draw_mesh(chunk);
    }
    let moving = world.player.position != world.player.position_prev;
    let target = if moving { 1.0 } else { 0.0 };
    animation.swing += (target - animation.swing) * (get_frame_time() * 10.0).min(1.0);
    let light = (view.up * 1.0 - view.forward * 0.8 + view.right * 0.5).normalize();
    draw_character(world, &view, light, animation.swing);

    set_default_camera();
    draw_hud(driver, input);
}

fn draw_character(world: &World, view: &Frame3, light: Vec3, swing: f32) {
    let player = &world.player;
    let facing = (view.forward * -(player.facing_z as f32) + view.right * player.facing_x as f32)
        .normalize();
    let side = facing.cross(view.up);
    // Local coordinates: x to the character's right, y up, z forward.
    let model = Mat4::from_cols(
        side.extend(0.0),
        view.up.extend(0.0),
        facing.extend(0.0),
        view.feet.extend(1.0),
    );

    let altitude = units(player.altitude_mu);
    let shadow_radius = 0.45 * (1.0 - altitude / 2.0).clamp(0.4, 1.0);
    draw_disc(&model, vec3(0.0, 0.03 - altitude, 0.0), shadow_radius);

    // Legs and arms swing with the distance walked, so the steps match the
    // ground speed at any tilt of the stick.
    let phase = world.distance_walked_mu as f32 / 1000.0 * 4.0;
    let step = phase.sin() * 0.18 * swing;
    let lift = phase.cos().abs() * 0.06 * swing;
    draw_box(
        &model,
        light,
        vec3(-0.14, 0.3 + lift, step),
        vec3(0.2, 0.6, 0.22),
        LIMB,
    );
    draw_box(
        &model,
        light,
        vec3(0.14, 0.3 + (0.06 * swing - lift), -step),
        vec3(0.2, 0.6, 0.22),
        LIMB,
    );
    draw_box(
        &model,
        light,
        vec3(0.0, 0.92, 0.0),
        vec3(0.58, 0.64, 0.36),
        BODY,
    );
    draw_box(
        &model,
        light,
        vec3(-0.39, 0.95, -step * 0.8),
        vec3(0.16, 0.52, 0.16),
        LIMB,
    );
    draw_box(
        &model,
        light,
        vec3(0.39, 0.95, step * 0.8),
        vec3(0.16, 0.52, 0.16),
        LIMB,
    );
    draw_head(&model, light, vec3(0.0, 1.52, 0.0), 0.3);
    draw_box(
        &model,
        light,
        vec3(-0.1, 1.57, 0.27),
        vec3(0.07, 0.09, 0.04),
        EYE,
    );
    draw_box(
        &model,
        light,
        vec3(0.1, 1.57, 0.27),
        vec3(0.07, 0.09, 0.04),
        EYE,
    );
}

/// A box in the character's local frame, each face lit by its own normal.
fn draw_box(model: &Mat4, light: Vec3, center: Vec3, size: Vec3, base: [f32; 3]) {
    let half = size / 2.0;
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let mut normal = Vec3::ZERO;
            normal[axis] = sign;
            let u = Vec3::new(normal.y.abs(), normal.z.abs(), normal.x.abs());
            let v = normal.cross(u);
            let world_normal = model.transform_vector3(normal).normalize();
            let color = shade(base, world_normal, light, CHARACTER_AMBIENT);
            let start = vertices.len() as u16;
            for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let local = center + (normal + u * a + v * b) * half;
                vertices.push(Vertex::new2(
                    model.transform_point3(local),
                    Vec2::ZERO,
                    color,
                ));
            }
            indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

fn draw_head(model: &Mat4, light: Vec3, center: Vec3, radius: f32) {
    const RINGS: u16 = 8;
    const SEGMENTS: u16 = 12;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for ring in 0..=RINGS {
        let polar = std::f32::consts::PI * f32::from(ring) / f32::from(RINGS);
        for segment in 0..=SEGMENTS {
            let azimuth = std::f32::consts::TAU * f32::from(segment) / f32::from(SEGMENTS);
            let normal = vec3(
                polar.sin() * azimuth.cos(),
                polar.cos(),
                polar.sin() * azimuth.sin(),
            );
            let world_normal = model.transform_vector3(normal).normalize();
            let color = shade(SKIN, world_normal, light, CHARACTER_AMBIENT);
            vertices.push(Vertex::new2(
                model.transform_point3(center + normal * radius),
                Vec2::ZERO,
                color,
            ));
        }
    }
    for ring in 0..RINGS {
        for segment in 0..SEGMENTS {
            let a = ring * (SEGMENTS + 1) + segment;
            let b = a + SEGMENTS + 1;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

fn draw_disc(model: &Mat4, center: Vec3, radius: f32) {
    const SEGMENTS: u16 = 20;
    let mut vertices = vec![Vertex::new2(
        model.transform_point3(center),
        Vec2::ZERO,
        SHADOW,
    )];
    let mut indices = Vec::new();
    for segment in 0..=SEGMENTS {
        let angle = std::f32::consts::TAU * f32::from(segment) / f32::from(SEGMENTS);
        let local = center + vec3(angle.cos(), 0.0, angle.sin()) * radius;
        vertices.push(Vertex::new2(
            model.transform_point3(local),
            Vec2::ZERO,
            SHADOW,
        ));
        if segment > 0 {
            indices.extend_from_slice(&[0, segment, segment + 1]);
        }
    }
    draw_mesh(&Mesh {
        vertices,
        indices,
        texture: None,
    });
}

fn draw_hud(driver: &Driver, input: &DeviceInput) {
    let world = driver.world();
    let font_size = (screen_height() * 0.06).max(20.0);
    let margin = font_size * 0.6;
    let meters = world.distance_walked_mu / 1000;
    draw_text(
        format!("walked {meters} m"),
        margin,
        margin + font_size * 0.6,
        font_size,
        TEXT,
    );

    let note = match driver.boot_outcome() {
        BootOutcome::SaveRejected(_) => Some("the save was damaged or old, so this is a new game"),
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
        draw_circle(
            knob.x,
            knob.y,
            radius * 0.35,
            Color::new(0.96, 0.45, 0.64, 0.5),
        );
    }
}
