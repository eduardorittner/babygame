//! Draws the world. Read-only: nothing here can change the simulation, so
//! floats and wall-clock animation are fine.

use babygame_core::constants::*;
use babygame_core::gear::{ItemId, BUNNY, ITEMS};
use babygame_core::land;
use babygame_core::village::HOUSE_IDS;
use babygame_core::{BootOutcome, Driver, Flight, Frame, HouseId, ItemKind, World};
use macroquad::models::Vertex;
use macroquad::prelude::*;

use crate::model::{Model, Part};
use crate::platform::DeviceInput;
use crate::scenery::{self, Scenery};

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

/// The vehicle paints, in the order of `babygame_core::gear::PAINTS`, as
/// sRGB. The first, "original", keeps the model's own colors.
const PAINT_COLORS: [Option<[f32; 3]>; PAINTS_COUNT] = [
    None,
    Some([0.98, 0.22, 0.56]),
    Some([0.76, 0.62, 0.98]),
    Some([0.56, 0.92, 0.78]),
    Some([0.13, 0.12, 0.15]),
    Some([0.62, 0.80, 1.0]),
];
/// How close (per channel) a vertex color must be to a vehicle's main
/// color to take the paint.
const PAINT_TOLERANCE: f32 = 0.04;

/// How long a message (a new area, the bunny, a lap) stays on screen.
const BANNER_SECONDS: f64 = 4.0;

/// Inside a house: the room is drawn on its own, away from the planet,
/// seen from a fixed camera in front of its open side.
const ROOM_CAMERA: Vec3 = Vec3::new(0.0, 3.6, 7.2);
const ROOM_TARGET: Vec3 = Vec3::new(0.0, 0.5, 0.0);
const ROOM_BACKDROP: Color = Color::new(0.98, 0.86, 0.90, 1.0);
/// The house panel covers part of the screen (web/inventory.css): the
/// bottom 58% on a narrow screen, a 440-point column on the right on a
/// wide one. The room is drawn in what is left.
const ROOM_PANEL_HEIGHT_FRACTION: f32 = 0.58;
const ROOM_PANEL_WIDTH_POINTS: f32 = 440.0;
const ROOM_WIDE_FROM_POINTS: f32 = 760.0;
/// The room's view is this wide for its height, or narrower (then the
/// field of view widens so the room still fits).
const ROOM_ASPECT_MIN: f32 = 1.2;
const ROOM_FOVY: f32 = 0.8;
/// Where she stands in the room, and her pet beside her.
const ROOM_STAND: Vec3 = Vec3::new(0.0, 0.0, 1.9);
const ROOM_PET: Vec3 = Vec3::new(0.8, 0.0, 2.0);
/// The home's furniture spots: a 3 by 3 grid this far apart.
const ROOM_SLOT_SPACING: f32 = 1.25;
const ROOM_SLOTS_Z: f32 = -0.5;
/// Her house's wardrobe, against the left wall at the front, its doors
/// facing into the room (+x); tapping it opens the wardrobe menu.
const ROOM_WARDROBE: Vec3 = Vec3::new(-1.95, 0.0, 1.45);
/// Its size: across its doors, deep and tall.
const ROOM_WARDROBE_SIZE: Vec3 = Vec3::new(1.0, 1.7, 0.45);
/// The table at the front right, with the "decorate" button over it.
const ROOM_TABLE: Vec3 = Vec3::new(1.85, 0.0, 1.7);
/// How high over the table the button floats.
const ROOM_TABLE_BUTTON_HEIGHT: f32 = 1.25;

/// Item pictures for the menus, rendered once at startup.
const THUMBNAIL_PIXELS: u32 = 128;
/// From the front, a little to her left and above.
const THUMBNAIL_VIEW: Vec3 = Vec3::new(0.5, 0.45, 1.0);

/// Built once at startup.
pub struct Scene {
    /// The planet with the closed land faded, for each number of open
    /// areas (index 0: one open).
    planet: Vec<Vec<Mesh>>,
    scenery: Scenery,
    character: Model,
    items: Model,
    village: Model,
    /// For each part of `items`: the radius it rolls on, if it is a wheel.
    wheel_radii: Vec<Option<f32>>,
    /// For each vehicle (by `ItemId::vehicle_index`): its main color, the
    /// one a paint replaces.
    vehicle_colors: [[f32; 3]; VEHICLES_COUNT],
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
    /// Open areas as of the last frame, to notice one opening.
    sections: Option<u8>,
    /// A message and until when (`get_time`) it shows.
    banner: Option<(String, f64)>,
    /// Creative mode: a small tag in the corner says so.
    pub creative: bool,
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
        let planet = (1..=SECTIONS_COUNT as u8)
            .map(|unlocked| {
                let mut chunks = Vec::new();
                let mut ring = 0;
                while ring < PLANET_RINGS {
                    let rings = PLANET_RINGS_PER_CHUNK.min(PLANET_RINGS - ring);
                    chunks.push(planet_chunk(ring, rings, unlocked));
                    ring += rings;
                }
                chunks
            })
            .collect();
        let items = Model::items();
        let wheel_radii = items.parts.iter().map(wheel_radius).collect();
        let mut vehicle_colors = [[0.0; 3]; VEHICLES_COUNT];
        for item in &ITEMS {
            if let Some(index) = item.id.vehicle_index() {
                vehicle_colors[index] = main_color(&items, item.key);
            }
        }
        Scene {
            planet,
            scenery: Scenery::new(SUN.normalize(), PLANET_AMBIENT),
            character: Model::character(),
            items,
            village: Model::village(),
            wheel_radii,
            vehicle_colors,
            outline: outline_material(),
        }
    }
}

/// The color most of a vehicle's painted body has (its wheels aside).
fn main_color(items: &Model, key: &str) -> [f32; 3] {
    let mut counts: Vec<([u8; 3], usize)> = Vec::new();
    for (_, part) in items.children_of(key) {
        if part.name.starts_with("wheel") {
            continue;
        }
        for primitive in part.primitives.iter().filter(|p| p.outlined) {
            for color in &primitive.colors {
                let quantized = color.map(|c| (c * 255.0).round() as u8);
                match counts.iter_mut().find(|(q, _)| *q == quantized) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((quantized, 1)),
                }
            }
        }
    }
    let (color, _) = counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .expect("every vehicle has a painted body");
    color.map(|c| f32::from(c) / 255.0)
}

/// Swaps one vertex color for another: a vehicle's paint.
#[derive(Clone, Copy)]
struct Recolor {
    from: [f32; 3],
    to: [f32; 3],
}

impl Recolor {
    fn apply(recolor: Option<Recolor>, color: [f32; 3]) -> [f32; 3] {
        match recolor {
            Some(r) if (0..3).all(|i| (color[i] - r.from[i]).abs() <= PAINT_TOLERANCE) => r.to,
            _ => color,
        }
    }
}

fn vehicle_recolor(scene: &Scene, world: &World, id: ItemId) -> Option<Recolor> {
    let index = id.vehicle_index()?;
    let to = PAINT_COLORS[usize::from(world.gear.custom(id).paint)]?;
    Some(Recolor {
        from: scene.vehicle_colors[index],
        to,
    })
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
fn planet_chunk(first: usize, count: usize, unlocked: u8) -> Mesh {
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
            let base = scenery::fade_if_closed(base, normal, unlocked);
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

fn player_frame(world: &World, alpha: f32, summit: Vec3) -> Frame3 {
    let player = &world.player;
    let up = direction(player.position_prev)
        .lerp(direction(player.position), alpha)
        .normalize();
    let forward_raw = direction(player.forward_prev).lerp(direction(player.forward), alpha);
    let forward = (forward_raw - up * forward_raw.dot(up)).normalize();
    let altitude = units(player.altitude_prev_mu)
        + (units(player.altitude_mu) - units(player.altitude_prev_mu)) * alpha;
    let feet = up * (units(PLANET_RADIUS_MU) + scenery::ground(up, summit) + altitude);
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
    note_news(animation, world, frame);
    if let Some(house) = world.inside {
        draw_room(scene, world, house);
        set_default_camera();
        draw_hud(driver, input, animation);
        return;
    }
    // Interpolate between the last two ticks so motion is smooth at any
    // refresh rate (60 Hz, 120 Hz ProMotion), not just at the tick rate.
    let alpha = frame.alpha_permille as f32 / 1000.0;
    let summit = scene.scenery.summit;
    let view = player_frame(world, alpha, summit);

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
    for chunk in &scene.planet[usize::from(world.sections_unlocked()) - 1] {
        draw_mesh(chunk);
    }
    scene.scenery.draw(world);
    let moving = world.player.position != world.player.position_prev;
    let target = if moving { 1.0 } else { 0.0 };
    animation.swing += (target - animation.swing) * (get_frame_time() * 10.0).min(1.0);
    let light = (view.up * 1.0 - view.forward * 0.8 + view.right * 0.5).normalize();
    for house in HOUSE_IDS {
        let center = direction(house.center());
        let door = direction(house.door());
        let frame = model_frame(center * units(PLANET_RADIUS_MU), center, door - center);
        for (_, part) in scene.village.children_of(house.key()) {
            draw_part(part, &(frame * part.local), light, &scene.outline, None);
        }
    }
    if let Some(pet) = world.gear.pet {
        let up = direction(pet.position);
        let feet = scenery::on_ground(up, summit, 0.0);
        let frame = model_frame(feet, up, direction(pet.heading));
        draw_disc(&frame, vec3(0.0, 0.03, 0.0), 0.25);
        draw_pet(scene, world, &frame, light);
    }
    if let (Some(vehicle), false) = (world.gear.vehicle, world.player.riding) {
        let up = direction(vehicle.position);
        let feet = scenery::on_ground(up, summit, 0.0);
        let frame = model_frame(feet, up, direction(vehicle.heading));
        draw_disc(
            &frame,
            vec3(0.0, 0.03, 0.0),
            vehicle_shadow_radius(vehicle.item),
        );
        draw_vehicle(scene, world, vehicle.item, &frame, light);
    }
    if !world.gear.owns(BUNNY) {
        draw_bunny_on_top(scene, light);
    }
    scenery::draw_arrow_home(
        world,
        view.feet - view.up * units(player_altitude(world)),
        view.up,
    );
    draw_character(scene, world, &view, light, animation.swing);

    set_default_camera();
    draw_hud(driver, input, animation);
}

fn player_altitude(world: &World) -> i32 {
    world.player.altitude_mu
}

/// The bunny waiting on the mountain top, hopping in place, facing the
/// plaza.
fn draw_bunny_on_top(scene: &Scene, light: Vec3) {
    let summit = land::mountain_summit();
    let up = direction(summit);
    let north = direction(land::local_axes(summit).0);
    let hop = ((get_time() as f32) * 4.0).sin().abs() * 0.15;
    let feet = scenery::on_ground(up, scene.scenery.summit, hop);
    let frame = model_frame(feet, up, north);
    draw_disc(&frame, vec3(0.0, 0.03 - hop, 0.0), 0.25);
    for (_, part) in scene.village.children_of(item_key(BUNNY)) {
        draw_part(part, &(frame * part.local), light, &scene.outline, None);
    }
}

/// Notices what the player should hear about: an area opening, the bunny
/// found, a lap finished.
fn note_news(animation: &mut Animation, world: &World, frame: &Frame) {
    let mut say = |text: String| {
        animation.banner = Some((text, get_time() + BANNER_SECONDS));
    };
    let unlocked = world.sections_unlocked();
    if animation.sections.is_some_and(|seen| unlocked > seen) {
        say(format!("Área {unlocked} liberada, baby! Vai explorar!"));
    }
    animation.sections = Some(unlocked);
    if frame.took_off {
        say("Decolou! Voa, baby!".to_owned());
    }
    if frame.found_bunny {
        say("Você achou um coelhinho! Agora ele é seu.".to_owned());
    }
    if let Some(ticks) = frame.lap_ticks {
        let record = if ticks == world.track.best_lap_ticks {
            " Recorde!"
        } else {
            ""
        };
        say(format!("Volta em {}!{record}", seconds(ticks)));
    }
}

/// Ticks as seconds with one decimal, Brazilian style: "8,4 s".
fn seconds(ticks: u32) -> String {
    let tenths = u64::from(ticks) * 10 / u64::from(TICKS_PER_SECOND);
    format!("{},{} s", tenths / 10, tenths % 10)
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
    match id.item().and_then(|item| item.vehicle) {
        Some(stats) if stats.flies => 1.3,
        _ if item_key(id) == "carrinho_rosa" => 1.0,
        _ => 0.55,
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
        draw_vehicle(scene, world, vehicle.item, &frame, light);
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

/// The parts of a worn item, each with the transform of the character
/// part of the same name, which it moves with.
fn worn_parts<'a>(
    scene: &'a Scene,
    key: &str,
    character_globals: &[Mat4],
) -> Vec<(&'a Part, Mat4)> {
    scene
        .items
        .children_of(key)
        .filter_map(|(_, part)| {
            let index = scene
                .character
                .parts
                .iter()
                .position(|c| c.name == part.name)?;
            Some((part, character_globals[index]))
        })
        .collect()
}

fn draw_worn(scene: &Scene, key: &str, character_globals: &[Mat4], light: Vec3) {
    for (part, global) in worn_parts(scene, key, character_globals) {
        draw_part(part, &global, light, &scene.outline, None);
    }
}

/// Draws a vehicle at `frame`, in its paint, its wheels turned by the
/// distance ridden.
fn draw_vehicle(scene: &Scene, world: &World, id: ItemId, frame: &Mat4, light: Vec3) {
    let ridden = (world.distance_ridden_mu % 1_000_000_000) as f32 / 1000.0;
    let recolor = vehicle_recolor(scene, world, id);
    for (index, part) in scene.items.children_of(item_key(id)) {
        let spin = if part.name == "propeller" {
            // Spins with the plane's speed, a few turns a second at most.
            let speed = if world.player.riding {
                world.player.ride_speed_mu_per_tick as f32 / 100.0
            } else {
                0.0
            };
            Mat4::from_rotation_z(get_time() as f32 * 25.0 * speed.min(1.0))
        } else {
            scene.wheel_radii[index].map_or(Mat4::IDENTITY, |radius| {
                Mat4::from_rotation_x(ridden / radius)
            })
        };
        draw_part(
            part,
            &(*frame * part.local * spin),
            light,
            &scene.outline,
            recolor,
        );
    }
}

/// Draws the pet that is out, and what it wears, at `frame`.
fn draw_pet(scene: &Scene, world: &World, frame: &Mat4, light: Vec3) {
    let Some(pet) = world.gear.pet else {
        return;
    };
    // A little hop as it trots: on screen only.
    let hop = ((get_time() as f32) * 9.0).sin().abs() * 0.03;
    let frame = *frame * Mat4::from_translation(vec3(0.0, hop, 0.0));
    let keys = [Some(pet.item), world.gear.pet_accessory];
    for key in keys.into_iter().flatten().map(item_key) {
        for (_, part) in scene.village.children_of(key) {
            draw_part(part, &(frame * part.local), light, &scene.outline, None);
        }
    }
}

/// Inside a house: its room, her standing in it, her pet beside her, and
/// at home, the furniture on its spots.
fn draw_room(scene: &Scene, world: &World, house: HouseId) {
    clear_background(ROOM_BACKDROP);
    set_camera(&RoomCamera::new());
    let light = (ROOM_CAMERA - ROOM_TARGET).normalize() + Vec3::Y * 0.6;
    let light = light.normalize();
    for (_, part) in scene.village.children_of("sala") {
        draw_part(part, &part.local, light, &scene.outline, None);
    }
    if house == HouseId::Home {
        let wardrobe = Mat4::from_translation(ROOM_WARDROBE)
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        for (_, part) in scene.village.children_of("guarda_roupa") {
            draw_part(part, &(wardrobe * part.local), light, &scene.outline, None);
        }
        let table = Mat4::from_translation(ROOM_TABLE);
        for (_, part) in scene.village.children_of("mesa_projetos") {
            draw_part(part, &(table * part.local), light, &scene.outline, None);
        }
        for (slot, placed) in world.home.slots.iter().enumerate() {
            let Some(placed) = placed else {
                continue;
            };
            let column = (slot % 3) as f32 - 1.0;
            let row = (slot / 3) as f32 - 1.0;
            let spot = vec3(
                column * ROOM_SLOT_SPACING,
                0.0,
                ROOM_SLOTS_Z + row * ROOM_SLOT_SPACING,
            );
            let frame = Mat4::from_translation(spot)
                * Mat4::from_rotation_y(f32::from(placed.rotation) * std::f32::consts::FRAC_PI_2);
            for (_, part) in scene.village.children_of(item_key(placed.item)) {
                draw_part(part, &(frame * part.local), light, &scene.outline, None);
            }
        }
    }
    if world.gear.pet.is_some() {
        draw_pet(scene, world, &Mat4::from_translation(ROOM_PET), light);
    }
    let time = get_time() as f32;
    let globals = draw_model(
        &scene.character,
        &scene.outline,
        &Mat4::from_translation(ROOM_STAND),
        light,
        |name| pose(name, 0.0, 0.0, time),
    );
    for worn in [world.gear.outfit, world.gear.accessory]
        .into_iter()
        .flatten()
    {
        draw_worn(scene, item_key(worn), &globals, light);
    }
}

/// Where the wardrobe and the table's button are on screen in her house,
/// as fractions of the screen (0 at the left and top, 1 at the right and
/// bottom), for the menu's buttons over them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HomeSpots {
    /// The wardrobe's box: left, top, right, bottom.
    pub wardrobe: [f32; 4],
    /// The point over the table.
    pub table: [f32; 2],
}

pub fn home_spots() -> HomeSpots {
    let matrix = RoomCamera::new().matrix;
    let project = |point: Vec3| {
        let clip = matrix * point.extend(1.0);
        [(clip.x / clip.w + 1.0) / 2.0, (1.0 - clip.y / clip.w) / 2.0]
    };
    // The wardrobe stands turned a quarter: its width runs along z.
    let size = ROOM_WARDROBE_SIZE;
    let mut wardrobe = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for x in [-size.z / 2.0, size.z / 2.0] {
        for y in [0.0, size.y] {
            for z in [-size.x / 2.0, size.x / 2.0] {
                let [sx, sy] = project(ROOM_WARDROBE + vec3(x, y, z));
                wardrobe = [
                    wardrobe[0].min(sx),
                    wardrobe[1].min(sy),
                    wardrobe[2].max(sx),
                    wardrobe[3].max(sy),
                ];
            }
        }
    }
    HomeSpots {
        wardrobe,
        table: project(ROOM_TABLE + Vec3::Y * ROOM_TABLE_BUTTON_HEIGHT),
    }
}

/// The room's camera: a perspective view squeezed into the part of the
/// screen the house panel leaves free.
struct RoomCamera {
    matrix: Mat4,
}

impl RoomCamera {
    fn new() -> RoomCamera {
        let (width, height) = (screen_width(), screen_height());
        // The free part, as fractions of the screen.
        let (free_width, free_height) = if width >= ROOM_WIDE_FROM_POINTS {
            (1.0 - ROOM_PANEL_WIDTH_POINTS / width, 1.0)
        } else {
            (1.0, 1.0 - ROOM_PANEL_HEIGHT_FRACTION)
        };
        let aspect = width * free_width / (height * free_height);
        let fovy = if aspect >= ROOM_ASPECT_MIN {
            ROOM_FOVY
        } else {
            2.0 * ((ROOM_FOVY / 2.0).tan() * ROOM_ASPECT_MIN / aspect).atan()
        };
        let view = Mat4::perspective_rh_gl(fovy, aspect, 0.1, 100.0)
            * Mat4::look_at_rh(ROOM_CAMERA, ROOM_TARGET, Vec3::Y);
        // Shrink the whole view into the free part: the left of the screen,
        // or its top.
        let squeeze = Mat4::from_cols(
            Vec4::new(free_width, 0.0, 0.0, 0.0),
            Vec4::new(0.0, free_height, 0.0, 0.0),
            Vec4::Z,
            Vec4::new(free_width - 1.0, 1.0 - free_height, 0.0, 1.0),
        );
        RoomCamera {
            matrix: squeeze * view,
        }
    }
}

impl Camera for RoomCamera {
    fn matrix(&self) -> Mat4 {
        self.matrix
    }

    fn depth_enabled(&self) -> bool {
        true
    }

    fn render_pass(&self) -> Option<macroquad::texture::RenderPass> {
        None
    }

    fn viewport(&self) -> Option<(i32, i32, i32, i32)> {
        None
    }
}

/// An item's picture, `width` by `height` RGBA pixels, top row first.
pub struct Thumbnail {
    pub item: ItemId,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What an item's picture shows: its parts, placed. Clothes and
/// accessories are shown on her, pet accessories on a kitten.
fn preview_parts(scene: &Scene, id: ItemId) -> Vec<(&Part, Mat4, Option<Recolor>)> {
    let item = id.item().expect("a catalog item");
    let placed = |model: &'static str| -> Vec<(&Part, Mat4, Option<Recolor>)> {
        let model = if model == "items" {
            &scene.items
        } else {
            &scene.village
        };
        model
            .children_of(item.key)
            .map(|(_, part)| (part, part.local, None))
            .collect()
    };
    match item.kind {
        ItemKind::Vehicle => placed("items"),
        ItemKind::Furniture | ItemKind::Pet => placed("village"),
        ItemKind::PetAccessory => {
            let mut parts: Vec<_> = scene
                .village
                .children_of("gatinho")
                .map(|(_, part)| (part, part.local, None))
                .collect();
            parts.extend(placed("village"));
            parts
        }
        ItemKind::Outfit | ItemKind::Accessory => {
            let mut globals: Vec<Mat4> = Vec::new();
            let mut parts = Vec::new();
            for part in &scene.character.parts {
                let parent = part.parent.map_or(Mat4::IDENTITY, |index| globals[index]);
                let global = parent * part.local;
                globals.push(global);
                parts.push((part, global, None));
            }
            parts.extend(
                worn_parts(scene, item.key, &globals)
                    .into_iter()
                    .map(|(part, global)| (part, global, None)),
            );
            parts
        }
    }
}

/// Renders every item's picture. Call once, before the first frame: it
/// draws into textures of its own and reads them back.
pub fn thumbnails(scene: &Scene) -> Vec<Thumbnail> {
    let size = THUMBNAIL_PIXELS;
    let target = render_target_ex(
        size,
        size,
        RenderTargetParams {
            sample_count: 1,
            depth: true,
        },
    );
    let mut thumbnails = Vec::with_capacity(ITEMS.len());
    for item in &ITEMS {
        let parts = preview_parts(scene, item.id);
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for (part, global, _) in &parts {
            for primitive in &part.primitives {
                for &position in &primitive.positions {
                    let p = global.transform_point3(position);
                    low = low.min(p);
                    high = high.max(p);
                }
            }
        }
        let center = (low + high) / 2.0;
        let radius = (high - low).length() / 2.0;
        let camera = Camera3D {
            position: center + THUMBNAIL_VIEW.normalize() * radius * 2.5,
            target: center,
            up: Vec3::Y,
            aspect: Some(1.0),
            render_target: Some(target.clone()),
            ..Default::default()
        };
        set_camera(&camera);
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        let light = (THUMBNAIL_VIEW.normalize() + Vec3::Y * 0.5).normalize();
        for (part, global, recolor) in &parts {
            draw_part(part, global, light, &scene.outline, *recolor);
        }
        // Switching cameras runs the queued draws.
        set_default_camera();
        let image = target.texture.get_texture_data();
        // GL reads from the bottom row up.
        let row_bytes = size as usize * 4;
        let rgba = image
            .bytes
            .chunks_exact(row_bytes)
            .rev()
            .flatten()
            .copied()
            .collect();
        thumbnails.push(Thumbnail {
            item: item.id,
            width: size,
            height: size,
            rgba,
        });
    }
    thumbnails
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
        draw_part(part, &global, light, outline, None);
    }
    globals
}

fn draw_part(
    part: &Part,
    global: &Mat4,
    light: Vec3,
    outline: &Material,
    recolor: Option<Recolor>,
) {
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
                    let base = Recolor::apply(recolor, base);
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

fn draw_hud(driver: &Driver, input: &DeviceInput, animation: &Animation) {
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

    draw_messages(world, animation, font_size);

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

/// Centered lines near the top: a banner, the lap clock, and why she
/// can't go on at a closed border.
fn draw_messages(world: &World, animation: &Animation, font_size: f32) {
    let mut lines: Vec<String> = Vec::new();
    if animation.creative {
        let size = font_size * 0.6;
        let tag = "modo criativo";
        let width = measure_text(tag, None, size as u16, 1.0).width;
        let backing = Color::new(1.0, 1.0, 1.0, 0.85);
        draw_rectangle(8.0, 8.0, width + 16.0, size * 1.3, backing);
        draw_text(tag, 16.0, 8.0 + size, size, TEXT);
    }
    if let Some((text, until)) = &animation.banner {
        if get_time() < *until {
            lines.push(text.clone());
        }
    }
    let track = &world.track;
    if let Some(lap) = track.lap.filter(|lap| lap.direction != 0) {
        let now = (world.tick - lap.start_tick) as u32;
        let mut clock = format!("volta: {}", seconds(now));
        if track.best_lap_ticks > 0 {
            clock.push_str(&format!("   recorde: {}", seconds(track.best_lap_ticks)));
        }
        lines.push(clock);
    }
    let player = &world.player;
    let in_a_plane = player.riding
        && world
            .gear
            .vehicle
            .and_then(|vehicle| vehicle.item.item())
            .and_then(|item| item.vehicle)
            .is_some_and(|stats| stats.flies);
    if in_a_plane && player.flight == Flight::Landed && land::on_runway(player.position) {
        lines.push("Acelera tudo na pista pra decolar!".to_owned());
    }
    let unlocked = world.sections_unlocked();
    if world.inside.is_none() && land::at_border(world.player.position, unlocked) {
        if let Some(missing) = land::stars_to_next_section(world.quests.stars_earned) {
            let plural = if missing == 1 { "" } else { "s" };
            lines.push(format!(
                "Daqui pra frente ainda tá fechadinho! Falta{} {missing} estrelinha{plural} de missões.",
                if missing == 1 { "" } else { "m" }
            ));
        }
    }
    let size = font_size * 0.75;
    let mut y = screen_height() * 0.16;
    for line in lines {
        let width = measure_text(&line, None, size as u16, 1.0).width;
        let scale = ((screen_width() - 24.0) / width).min(1.0);
        let size = size * scale;
        let width = width * scale;
        let x = (screen_width() - width) / 2.0;
        draw_rectangle(
            x - 10.0,
            y - size,
            width + 20.0,
            size * 1.4,
            Color::new(1.0, 1.0, 1.0, 0.8),
        );
        draw_text(&line, x, y, size, TEXT);
        y += size * 1.7;
    }
}
