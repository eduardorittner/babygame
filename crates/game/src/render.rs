//! Draws the world. Read-only: nothing here can change the simulation, so
//! floats and wall-clock animation are fine.

use babygame_core::constants::*;
use babygame_core::gear::ItemId;
use babygame_core::{BootOutcome, Driver, Frame, World};
use macroquad::models::Vertex;
use macroquad::prelude::*;

use crate::model::{Model, Part};
use crate::platform::DeviceInput;

/// The camera aims a little ahead of her, so more of where she is going
/// shows. Its distance and angle come from `View`.
const CAMERA_LOOK_AHEAD: f32 = 1.0;

const SKY: Color = Color::new(0.80, 0.88, 0.98, 1.0);
const GRASS_LIGHT: [f32; 3] = [0.70, 0.90, 0.56];
const GRASS_DARK: [f32; 3] = [0.42, 0.72, 0.46];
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

/// The cartoon outline: each body surface drawn again, pushed out along its
/// normals, in ink, showing only its inside (back faces). The inside peeks
/// out only around the edges of the shape as seen from the camera, which
/// draws a line along every silhouette, including an ear in front of the
/// head. In meters; she is about 1 m tall.
const OUTLINE_WIDTH: f32 = 0.022;
const OUTLINE_INK: Color = Color::new(0.0, 0.0, 0.0, 1.0);

/// Steps per meter walked: her legs are short, so she takes quick steps.
const STEPS_PHASE_PER_METER: f32 = 7.0;
/// How far (radians) a leg swings forward and back.
const STRIDE_RADIANS: f32 = 0.65;

/// macroquad's own 3D vertex shader and a flat fragment shader; only the
/// pipeline differs (front faces culled, so only the inside is drawn).
const OUTLINE_VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
}"#;
const OUTLINE_FRAGMENT: &str = r#"#version 100
varying lowp vec4 color;
void main() {
    gl_FragColor = color;
}"#;

/// Steps per meter ridden, for the bicycle's pedals.
const PEDAL_PHASE_PER_METER: f32 = 4.0;

/// Built once at startup.
pub struct Scene {
    planet: Vec<Mesh>,
    character: Model,
    items: Model,
    /// For each part of `items`: the radius it rolls on, if it is a wheel.
    wheel_radii: Vec<Option<f32>>,
    outline: Material,
}

fn outline_material() -> Material {
    let pipeline_params = PipelineParams {
        cull_face: miniquad::CullFace::Front,
        depth_test: Comparison::LessOrEqual,
        depth_write: true,
        ..Default::default()
    };
    load_material(
        ShaderSource::Glsl {
            vertex: OUTLINE_VERTEX,
            fragment: OUTLINE_FRAGMENT,
        },
        MaterialParams {
            pipeline_params,
            ..Default::default()
        },
    )
    // The shaders are compiled in, so a failure is a build bug.
    .expect("the outline shaders compile")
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
        let items = Model::items();
        let wheel_radii = items.parts.iter().map(wheel_radius).collect();
        Scene {
            planet,
            character: Model::character(),
            items,
            wheel_radii,
            outline: outline_material(),
        }
    }
}

/// A wheel turns around its own X axis: its radius is how far its tire
/// reaches from that axis.
fn wheel_radius(part: &Part) -> Option<f32> {
    if !part.name.starts_with("wheel") {
        return None;
    }
    part.primitives
        .iter()
        .flat_map(|primitive| &primitive.positions)
        .map(|p| (p.y * p.y + p.z * p.z).sqrt())
        .reduce(f32::max)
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

    let framing = input.view();
    let height = framing.pitch.sin() * framing.distance;
    let back = framing.pitch.cos() * framing.distance;

    clear_background(SKY);
    set_camera(&Camera3D {
        position: view.feet + view.up * height - view.forward * back,
        target: view.feet + view.up * 0.5 + view.forward * CAMERA_LOOK_AHEAD,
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
    if let (Some(vehicle), false) = (world.gear.vehicle, world.player.riding) {
        let up = direction(vehicle.position);
        let feet = up * units(PLANET_RADIUS_MU);
        let frame = model_frame(feet, up, direction(vehicle.heading));
        draw_disc(
            &frame,
            vec3(0.0, 0.03, 0.0),
            vehicle_shadow_radius(vehicle.item),
        );
        draw_vehicle(scene, vehicle.item, &frame, light, world.distance_ridden_mu);
    }
    draw_character(scene, world, &view, light, animation.swing);

    set_default_camera();
    draw_hud(driver, input);
}

/// A model's frame on the planet. Local coordinates follow glTF: x to the
/// model's left, y up, z forward. up x facing gives a proper rotation (no
/// mirroring).
fn model_frame(feet: Vec3, up: Vec3, facing: Vec3) -> Mat4 {
    let facing = (facing - up * facing.dot(up)).normalize();
    let side = up.cross(facing);
    Mat4::from_cols(
        side.extend(0.0),
        up.extend(0.0),
        facing.extend(0.0),
        feet.extend(1.0),
    )
}

fn item_key(id: ItemId) -> &'static str {
    id.item().expect("the core only keeps real items").key
}

fn vehicle_shadow_radius(id: ItemId) -> f32 {
    if item_key(id) == "carrinho_rosa" {
        1.0
    } else {
        0.55
    }
}

fn draw_character(scene: &Scene, world: &World, view: &Frame3, light: Vec3, swing: f32) {
    let player = &world.player;
    let frame = model_frame(view.feet, view.up, direction(player.facing));
    let altitude = units(player.altitude_mu);
    let lift = (1.0 - altitude / 2.0).clamp(0.4, 1.0);
    let time = get_time() as f32;
    let riding = world.gear.vehicle.filter(|_| player.riding);

    let globals = if let Some(vehicle) = riding {
        draw_disc(
            &frame,
            vec3(0.0, 0.03 - altitude, 0.0),
            vehicle_shadow_radius(vehicle.item) * lift,
        );
        draw_vehicle(scene, vehicle.item, &frame, light, world.distance_ridden_mu);
        let key = item_key(vehicle.item);
        let seat = scene
            .items
            .children_of(key)
            .find(|(_, part)| part.name == "seat")
            .map_or(Mat4::IDENTITY, |(_, part)| part.local);
        let pedal = world.distance_ridden_mu as f32 / 1000.0 * PEDAL_PHASE_PER_METER;
        draw_model(
            &scene.character,
            &scene.outline,
            &(frame * seat),
            light,
            |name| ride_pose(key, name, pedal, time),
        )
    } else {
        draw_disc(&frame, vec3(0.0, 0.03 - altitude, 0.0), 0.4 * lift);
        // Limbs swing with the distance walked, so the steps match the
        // ground speed at any tilt of the stick.
        let phase = world.distance_walked_mu as f32 / 1000.0 * STEPS_PHASE_PER_METER;
        let stride = phase.sin() * STRIDE_RADIANS * swing;
        let bob = phase.cos().abs() * 0.04 * swing;
        let frame = frame * Mat4::from_translation(vec3(0.0, bob, 0.0));
        draw_model(&scene.character, &scene.outline, &frame, light, |name| {
            pose(name, stride, swing, time)
        })
    };
    for worn in [world.gear.outfit, world.gear.accessory]
        .into_iter()
        .flatten()
    {
        draw_worn(scene, item_key(worn), &globals, light);
    }
}

/// Draws a worn item: each of its parts moves with the character part of
/// the same name.
fn draw_worn(scene: &Scene, key: &str, character_globals: &[Mat4], light: Vec3) {
    for (_, part) in scene.items.children_of(key) {
        let Some(index) = scene
            .character
            .parts
            .iter()
            .position(|c| c.name == part.name)
        else {
            continue;
        };
        draw_part(part, &character_globals[index], light, &scene.outline);
    }
}

/// Draws a vehicle at `frame`, its wheels turned by the distance ridden.
fn draw_vehicle(scene: &Scene, id: ItemId, frame: &Mat4, light: Vec3, ridden_mu: u64) {
    let ridden = (ridden_mu % 1_000_000_000) as f32 / 1000.0;
    for (index, part) in scene.items.children_of(item_key(id)) {
        let spin = scene.wheel_radii[index].map_or(Mat4::IDENTITY, |radius| {
            Mat4::from_rotation_x(ridden / radius)
        });
        draw_part(part, &(*frame * part.local * spin), light, &scene.outline);
    }
}

/// Her pose on a vehicle: hands on the handlebar or the wheel, and on the
/// bicycle, feet going round with the pedals.
fn ride_pose(vehicle: &str, name: &str, pedal: f32, time: f32) -> Mat4 {
    let (arms, legs, pedaling) = match vehicle {
        "bicicleta" => (-1.0, -1.1, 0.45),
        "patinete" => (-1.6, 0.0, 0.0),
        _ => (-1.25, -1.45, 0.0),
    };
    match name {
        "tail" => Mat4::from_rotation_z((time * 2.6).sin() * 0.15) * Mat4::from_rotation_x(-1.3),
        "arm_left" | "arm_right" => Mat4::from_rotation_x(arms),
        "leg_left" => Mat4::from_rotation_x(legs + pedal.sin() * pedaling),
        "leg_right" => Mat4::from_rotation_x(legs - pedal.sin() * pedaling),
        _ => Mat4::IDENTITY,
    }
}

/// Extra rotation for a part, around its own origin (the joint).
fn pose(name: &str, stride: f32, swing: f32, time: f32) -> Mat4 {
    match name {
        // The tail sways side to side all the time, and lifts while walking.
        "tail" => {
            Mat4::from_rotation_z((time * 2.6).sin() * 0.3) * Mat4::from_rotation_x(-0.35 * swing)
        }
        // A small head tilt in step with the walk.
        "head" => Mat4::from_rotation_z(stride * 0.08),
        "leg_left" => Mat4::from_rotation_x(stride),
        "leg_right" => Mat4::from_rotation_x(-stride),
        // Arms swing against the legs on the same side, like real walking.
        "arm_left" => Mat4::from_rotation_x(-stride * 0.8),
        "arm_right" => Mat4::from_rotation_x(stride * 0.8),
        _ => Mat4::IDENTITY,
    }
}

/// Draws every part of `model`, each lit per vertex, and returns each
/// part's final transform. Parts come parents first, so one pass computes
/// them all.
fn draw_model(
    model: &Model,
    outline: &Material,
    frame: &Mat4,
    light: Vec3,
    pose: impl Fn(&str) -> Mat4,
) -> Vec<Mat4> {
    let mut globals: Vec<Mat4> = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        let parent = part.parent.map_or(*frame, |index| globals[index]);
        let global = parent * part.local * pose(&part.name);
        globals.push(global);
        draw_part(part, &global, light, outline);
    }
    globals
}

fn draw_part(part: &Part, global: &Mat4, light: Vec3, outline: &Material) {
    {
        let global = *global;
        for primitive in &part.primitives {
            let vertices = primitive
                .positions
                .iter()
                .zip(&primitive.normals)
                .zip(&primitive.colors)
                .map(|((&position, &normal), &base)| {
                    let world_normal = global.transform_vector3(normal).normalize_or_zero();
                    let color = shade(base, world_normal, light, CHARACTER_AMBIENT);
                    Vertex::new2(global.transform_point3(position), Vec2::ZERO, color)
                })
                .collect();
            draw_mesh(&Mesh {
                vertices,
                indices: primitive.indices.clone(),
                texture: None,
            });
            if primitive.outlined {
                draw_outline(primitive, &global, outline);
            }
        }
    }
}

fn draw_outline(primitive: &crate::model::Primitive, global: &Mat4, outline: &Material) {
    let vertices = primitive
        .positions
        .iter()
        .zip(&primitive.normals)
        .map(|(&position, &normal)| {
            let world_normal = global.transform_vector3(normal).normalize_or_zero();
            let world = global.transform_point3(position) + world_normal * OUTLINE_WIDTH;
            Vertex::new2(world, Vec2::ZERO, OUTLINE_INK)
        })
        .collect();
    gl_use_material(outline);
    draw_mesh(&Mesh {
        vertices,
        indices: primitive.indices.clone(),
        texture: None,
    });
    gl_use_default_material();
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
    // From the shorter side, so portrait phones get the same size as
    // landscape, and the note leaves room for the quest menu's corner.
    let font_size = (screen_width().min(screen_height()) * 0.055).clamp(18.0, 30.0);
    let margin = font_size * 0.6;

    let note = match driver.boot_outcome() {
        BootOutcome::SaveRejected(_) => {
            Some("o save tava estragado ou velhinho, então começamos um jogo novo")
        }
        BootOutcome::StorageFailed => Some("esse navegador não deixa salvar o progresso"),
        BootOutcome::NewGame | BootOutcome::Loaded => None,
    };
    let note_ticks = u64::from(TICKS_PER_SECOND) * 5;
    if let (Some(note), true) = (note, world.tick < note_ticks) {
        // Wrapped to stay clear of the bunny tag and the quest button in
        // the top-right corner (about 160 points wide).
        let size = font_size * 0.6;
        let width_max = (screen_width() - margin - 170.0).max(120.0);
        let mut lines: Vec<String> = Vec::new();
        for word in note.split(' ') {
            let fits = lines.last().is_some_and(|line| {
                measure_text(format!("{line} {word}").as_str(), None, size as u16, 1.0).width
                    <= width_max
            });
            match lines.last_mut() {
                Some(line) if fits => {
                    line.push(' ');
                    line.push_str(word);
                }
                _ => lines.push(word.to_owned()),
            }
        }
        for (index, line) in lines.iter().enumerate() {
            let y = margin + size + index as f32 * size * 1.3;
            draw_text(line, margin, y, size, TEXT);
        }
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
