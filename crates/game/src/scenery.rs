//! The land drawn around the village: the faded closed areas and their
//! fences, the mountain, the garden, the dirt track, the runway, the beacon over her
//! house and the arrow at her feet that points home. Meshes that never
//! change are built once; the rest is cheap enough to build each frame.
//! Shapes come from the core's numbers (`babygame_core::land`), so what
//! is drawn is where the rules say it is.

use babygame_core::constants::*;
use babygame_core::land;
use babygame_core::{HouseId, World};
use macroquad::models::Vertex;
use macroquad::prelude::*;

/// What closed land is faded toward: a soft lavender haze.
const HAZE: [f32; 3] = [0.80, 0.78, 0.90];
const HAZE_AMOUNT: f32 = 0.6;
const DIRT: [f32; 3] = [0.66, 0.48, 0.32];
const DIRT_DARK: [f32; 3] = [0.46, 0.31, 0.20];
const GRASS: [f32; 3] = [0.50, 0.80, 0.46];
const ROCK: [f32; 3] = [0.64, 0.60, 0.58];
const SNOW: [f32; 3] = [1.0, 0.99, 1.0];
const FENCE_PINK: [f32; 3] = [1.0, 0.50, 0.70];
const FENCE_WHITE: [f32; 3] = [1.0, 0.97, 0.97];
const ASPHALT: [f32; 3] = [0.36, 0.34, 0.40];
const BEACON: Color = Color::new(1.0, 0.45, 0.68, 1.0);
const ARROW: Color = Color::new(0.95, 0.20, 0.50, 1.0);
/// The flowers' colors, by kind: pink, lilac, white, yellow.
const FLOWERS: [Color; FLOWER_KINDS as usize] = [
    Color::new(1.0, 0.45, 0.70, 1.0),
    Color::new(0.72, 0.55, 1.0, 1.0),
    Color::new(1.0, 1.0, 1.0, 1.0),
    Color::new(1.0, 0.86, 0.25, 1.0),
];
const STEM: Color = Color::new(0.25, 0.62, 0.30, 1.0);

/// The arrow home shows when she is farther than this from the door.
const ARROW_FROM_M: f32 = 6.0;

fn radius() -> f32 {
    PLANET_RADIUS_MU as f32 / 1000.0
}

fn meters(mu: i32) -> f32 {
    mu as f32 / 1000.0
}

pub fn direction(v: babygame_core::Vec3) -> Vec3 {
    vec3(v.x as f32, v.y as f32, v.z as f32) / ONE as f32
}

fn shade(base: [f32; 3], normal: Vec3, sun: Vec3, ambient: f32) -> Color {
    let light = ambient + (1.0 - ambient) * normal.dot(sun).max(0.0);
    Color::new(base[0] * light, base[1] * light, base[2] * light, 1.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Whether a direction from the planet's center is in a closed area.
pub fn is_closed(normal: Vec3, unlocked: u8) -> bool {
    let Some(&floor) = land::SECTION_FLOOR_Y.get(usize::from(unlocked) - 1) else {
        return false;
    };
    normal.y < floor as f32 / ONE as f32
}

/// A planet vertex's color with the closed land faded.
pub fn fade_if_closed(base: [f32; 3], normal: Vec3, unlocked: u8) -> [f32; 3] {
    if is_closed(normal, unlocked) {
        mix(base, HAZE, HAZE_AMOUNT)
    } else {
        base
    }
}

/// North and east along the surface at a place, as floats.
fn axes(center: babygame_core::Vec3) -> (Vec3, Vec3) {
    let (north, east) = land::local_axes(center);
    (direction(north), direction(east))
}

/// The point `north` and `east` meters away from `center` (a unit
/// direction), as a unit direction. Short distances only.
fn around(center: Vec3, north_axis: Vec3, east_axis: Vec3, north: f32, east: f32) -> Vec3 {
    (center + (north_axis * north + east_axis * east) / radius()).normalize()
}

/// How high the ground is in this direction: the mountain, as in
/// `land::ground_mu`.
pub fn ground(normal: Vec3, summit: Vec3) -> f32 {
    let chord = (normal - summit).length() * radius();
    let hill = meters(MOUNTAIN_RADIUS_MU);
    if chord >= hill {
        return 0.0;
    }
    meters(MOUNTAIN_HEIGHT_MU) * (1.0 - chord * chord / (hill * hill))
}

/// A point on the ground (plus `lift` meters) in this direction.
pub fn on_ground(normal: Vec3, summit: Vec3, lift: f32) -> Vec3 {
    normal * (radius() + ground(normal, summit) + lift)
}

/// Meshes built once.
pub struct Scenery {
    pub summit: Vec3,
    mountain: Mesh,
    track: Mesh,
    garden: Mesh,
    runway: Mesh,
    /// The fence on each border between areas, index 0 for the first.
    fences: Vec<Mesh>,
    beacon: Mesh,
}

impl Scenery {
    pub fn new(sun: Vec3, ambient: f32) -> Scenery {
        let summit = direction(land::mountain_summit());
        Scenery {
            summit,
            mountain: mountain(summit, sun, ambient),
            track: track(sun, ambient),
            garden: garden(sun, ambient),
            runway: runway(sun, ambient),
            fences: (1..SECTIONS_COUNT)
                .map(|b| fence(b, sun, ambient))
                .collect(),
            beacon: beacon(),
        }
    }

    pub fn draw(&self, world: &World) {
        let unlocked = world.sections_unlocked();
        draw_mesh(&self.mountain);
        draw_mesh(&self.track);
        draw_mesh(&self.garden);
        draw_mesh(&self.runway);
        if let Some(fence) = self.fences.get(usize::from(unlocked) - 1) {
            draw_mesh(fence);
        }
        draw_mesh(&self.beacon);
        draw_flowers(world);
    }
}

/// A grid of quads from `rows` x `columns` points, as one mesh.
fn grid_mesh(points: &[Vec3], colors: &[Color], rows: usize, columns: usize) -> Mesh {
    assert_eq!(points.len(), rows * columns);
    let vertices = points
        .iter()
        .zip(colors)
        .map(|(&p, &c)| Vertex::new2(p, Vec2::ZERO, c))
        .collect();
    let mut indices = Vec::new();
    for row in 0..rows - 1 {
        for column in 0..columns - 1 {
            let a = (row * columns + column) as u16;
            let b = a + columns as u16;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    assert!(indices.len() < 5000, "one draw call holds 5000 indices");
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// The hill, from its top out to where it meets the plain: grass, then
/// rock, then snow on top.
fn mountain(summit: Vec3, sun: Vec3, ambient: f32) -> Mesh {
    const RINGS: usize = 15;
    const SEGMENTS: usize = 48;
    let (north, east) = axes(land::mountain_summit());
    let hill = meters(MOUNTAIN_RADIUS_MU);
    let height = meters(MOUNTAIN_HEIGHT_MU);
    let mut points = Vec::new();
    for ring in 0..=RINGS {
        let r = hill * 1.02 * ring as f32 / RINGS as f32;
        for segment in 0..=SEGMENTS {
            let angle = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let normal = around(summit, north, east, r * angle.sin(), r * angle.cos());
            points.push(on_ground(normal, summit, 0.0));
        }
    }
    let columns = SEGMENTS + 1;
    let colors = (0..points.len())
        .map(|index| {
            let (ring, segment) = (index / columns, index % columns);
            let p = points[index];
            let up = p.normalize();
            let h = p.length() - radius();
            let t = h / height;
            let base = if t > 0.8 {
                SNOW
            } else {
                mix(GRASS, ROCK, (t / 0.8).powf(1.5))
            };
            // The surface's normal from its neighbors on the grid.
            let at = |r: usize, s: usize| points[r.min(RINGS) * columns + s % SEGMENTS];
            let across = at(ring + 1, segment) - at(ring.saturating_sub(1), segment);
            let along = at(ring, segment + 1) - at(ring, segment + SEGMENTS - 1);
            let mut normal = across.cross(along).normalize_or_zero();
            if normal.dot(up) < 0.0 {
                normal = -normal;
            }
            if ring == 0 {
                normal = up;
            }
            shade(base, normal, sun, ambient)
        })
        .collect::<Vec<_>>();
    grid_mesh(&points, &colors, RINGS + 1, columns)
}

/// The dirt ring, with a white line where laps would start.
fn track(sun: Vec3, ambient: f32) -> Mesh {
    const SEGMENTS: usize = 72;
    let center_core = land::track_center();
    let center = direction(center_core);
    let (north, east) = axes(center_core);
    let inner = meters(TRACK_RADIUS_INNER_MU);
    let outer = meters(TRACK_RADIUS_OUTER_MU);
    let mut points = Vec::new();
    let mut colors = Vec::new();
    for radius_m in [inner, outer] {
        for segment in 0..=SEGMENTS {
            let angle = std::f32::consts::TAU * segment as f32 / SEGMENTS as f32;
            let normal = around(
                center,
                north,
                east,
                radius_m * angle.sin(),
                radius_m * angle.cos(),
            );
            points.push(normal * (radius() + 0.03));
            // Stripes of lighter dirt, and the white start line due east.
            let base = if segment == 0 || segment == SEGMENTS {
                FENCE_WHITE
            } else if segment % 6 < 3 {
                DIRT
            } else {
                mix(DIRT, DIRT_DARK, 0.3)
            };
            colors.push(shade(base, normal, sun, ambient));
        }
    }
    grid_mesh(&points, &colors, 2, SEGMENTS + 1)
}

/// A point on the runway, `along` meters from the south pole toward +x
/// and `across` meters toward +z, as a unit direction (as in
/// `land::runway_point`).
fn runway_at(along: f32, across: f32) -> Vec3 {
    let angle = along / radius();
    (vec3(angle.sin(), -angle.cos(), 0.0) + vec3(0.0, 0.0, across / radius())).normalize()
}

/// The runway across the south pole: grey, with white dashes down the
/// middle and white bars at both ends.
fn runway(sun: Vec3, ambient: f32) -> Mesh {
    let half_length = meters(RUNWAY_HALF_LENGTH_MU);
    let half_width = meters(RUNWAY_HALF_WIDTH_MU);
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let mut quad = |a0: f32, a1: f32, c0: f32, c1: f32, lift: f32, base: [f32; 3]| {
        let first = vertices.len() as u16;
        for (along, across) in [(a0, c0), (a0, c1), (a1, c1), (a1, c0)] {
            let normal = runway_at(along, across);
            vertices.push(Vertex::new2(
                normal * (radius() + lift),
                Vec2::ZERO,
                shade(base, normal, sun, ambient),
            ));
        }
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    };
    // The strip, in pieces small enough to follow the curve, a little
    // above the planet's own (flat, so slightly low) triangles.
    const ALONG: usize = 40;
    const ACROSS: usize = 4;
    let step = 2.0 * half_length / ALONG as f32;
    let width = 2.0 * half_width / ACROSS as f32;
    for piece in 0..ALONG {
        let a0 = -half_length + step * piece as f32;
        for column in 0..ACROSS {
            let c0 = -half_width + width * column as f32;
            quad(a0, a0 + step, c0, c0 + width, 0.12, ASPHALT);
        }
    }
    // Dashes down the middle.
    let mut along = -half_length + 3.0;
    while along + 1.5 < half_length - 3.0 {
        quad(along, along + 1.5, -0.12, 0.12, 0.14, FENCE_WHITE);
        along += 3.0;
    }
    // Bars across both ends.
    for end in [-1.0, 1.0] {
        let a = end * (half_length - 1.0);
        for bar in 0..5 {
            let c = -half_width + 0.5 + bar as f32 * (2.0 * half_width - 1.0) / 4.0;
            quad(a - 0.8, a + 0.8, c - 0.15, c + 0.15, 0.14, FENCE_WHITE);
        }
    }
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// The garden's plots of dark soil.
fn garden(sun: Vec3, ambient: f32) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let (north, east) = axes(land::garden_center());
    let half = meters(GARDEN_PLOT_SPACING_MU) * 0.38;
    for plot in 0..GARDEN_PLOTS {
        let center = direction(land::garden_plot(plot));
        let first = vertices.len() as u16;
        for (n, e) in [(-half, -half), (-half, half), (half, half), (half, -half)] {
            let normal = around(center, north, east, n, e);
            vertices.push(Vertex::new2(
                normal * (radius() + 0.04),
                Vec2::ZERO,
                shade(DIRT_DARK, normal, sun, ambient),
            ));
        }
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// A pink and white ribbon on posts around a border: past it the land is
/// still closed.
fn fence(border: usize, sun: Vec3, ambient: f32) -> Mesh {
    let y = land::SECTION_FLOOR_Y[border - 1] as f32 / ONE as f32;
    let across = (1.0 - y * y).sqrt();
    let around_m = std::f32::consts::TAU * across * radius();
    let posts = (around_m / 2.0).round() as usize;
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    let at = |index: usize| {
        let angle = std::f32::consts::TAU * index as f32 / posts as f32;
        vec3(across * angle.cos(), y, across * angle.sin())
    };
    let mut quad = |corners: [Vec3; 4], color: Color| {
        let first = vertices.len() as u16;
        for corner in corners {
            vertices.push(Vertex::new2(corner, Vec2::ZERO, color));
        }
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    };
    for index in 0..posts {
        let (a, b) = (at(index), at(index + 1));
        let base = if index % 2 == 0 {
            FENCE_PINK
        } else {
            FENCE_WHITE
        };
        let color = shade(base, a, sun, ambient);
        let lift = |n: Vec3, h: f32| n * (radius() + h);
        quad(
            [lift(a, 0.45), lift(b, 0.45), lift(b, 0.7), lift(a, 0.7)],
            color,
        );
        // The post: a thin upright, across the ribbon.
        let side = (b - a).normalize() * 0.05;
        let post = shade(FENCE_WHITE, a, sun, ambient);
        let foot = lift(a, 0.0);
        let top = lift(a, 0.85);
        quad([foot - side, foot + side, top + side, top - side], post);
    }
    assert!(indices.len() < 5000);
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// A tall pink column over her house, seen from across the plaza.
fn beacon() -> Mesh {
    let center = direction(HouseId::Home.center());
    let (north, east) = axes(HouseId::Home.center());
    let width = 0.18;
    let corners = [
        north * width + east * width,
        -north * width + east * width,
        -north * width - east * width,
        north * width - east * width,
    ];
    let bottom = center * (radius() + 4.2);
    let top = center * (radius() + 14.0);
    let mut vertices = Vec::new();
    let mut indices: Vec<u16> = Vec::new();
    for side in 0..4 {
        let (a, b) = (corners[side], corners[(side + 1) % 4]);
        let first = vertices.len() as u16;
        let tint = if side % 2 == 0 { 1.0 } else { 0.85 };
        let color = Color::new(BEACON.r * tint, BEACON.g * tint, BEACON.b * tint, 1.0);
        for p in [bottom + a, bottom + b, top + b, top + a] {
            vertices.push(Vertex::new2(p, Vec2::ZERO, color));
        }
        indices.extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// Each planted plot: a little bed of three flowers, taller and fuller as
/// they grow.
fn draw_flowers(world: &World) {
    let (north, east) = axes(land::garden_center());
    for (plot, planted) in world.garden.plots.iter().enumerate() {
        let Some(planted) = planted else { continue };
        let stage = f32::from(planted.stage(world.tick));
        let center = direction(land::garden_plot(plot));
        let color = FLOWERS[usize::from(planted.flower)];
        for (n, e) in [(0.25, -0.25), (-0.2, 0.0), (0.25, 0.25)] {
            let normal = around(center, north, east, n, e);
            let foot = normal * (radius() + 0.04);
            let head = foot + normal * (0.15 + 0.15 * stage);
            draw_line_3d(foot, head, STEM);
            let size = 0.05 + 0.06 * stage;
            let bloom = if stage < 1.0 { STEM } else { color };
            draw_sphere(head, size, None, bloom);
            if stage >= 2.0 {
                draw_sphere(head, size * 0.45, None, Color::new(1.0, 0.9, 0.4, 1.0));
            }
        }
    }
}

/// A flat arrow on the ground around her feet, pointing to her house's
/// door, when she is far from it.
pub fn draw_arrow_home(world: &World, feet: Vec3, up: Vec3) {
    if world.inside.is_some() {
        return;
    }
    let door = direction(HouseId::Home.door()) * radius();
    let to_door = door - feet;
    if to_door.length() < ARROW_FROM_M {
        return;
    }
    let ahead = (to_door - up * to_door.dot(up)).normalize_or_zero();
    if ahead == Vec3::ZERO {
        return;
    }
    let side = up.cross(ahead) * 0.5;
    let base = feet + up * 0.08;
    let point = |forward: f32, across: f32| base + ahead * forward + side * across;
    let vertices = [
        point(1.75, 0.0),
        point(1.15, 0.7),
        point(1.15, -0.7),
        point(1.2, 0.22),
        point(1.2, -0.22),
        point(0.7, 0.22),
        point(0.7, -0.22),
    ]
    .map(|p| Vertex::new2(p, Vec2::ZERO, ARROW))
    .to_vec();
    draw_mesh(&Mesh {
        vertices,
        indices: vec![0, 1, 2, 3, 4, 5, 4, 6, 5],
        texture: None,
    });
}
