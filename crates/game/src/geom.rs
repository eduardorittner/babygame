//! Float helpers shared by the renderer and the scenery: core units to
//! meters, flat vertex lighting, and a builder for meshes made of quads.

use babygame_core::constants::{ONE, PLANET_RADIUS_MU};
use macroquad::models::Vertex;
use macroquad::prelude::*;

/// macroquad clamps a draw call at 5000 indices.
pub const MESH_INDICES_MAX: usize = 5000;

pub fn meters(mu: i32) -> f32 {
    mu as f32 / 1000.0
}

pub fn planet_radius() -> f32 {
    meters(PLANET_RADIUS_MU)
}

/// A core fixed-point unit vector as a float one.
pub fn direction(v: babygame_core::Vec3) -> Vec3 {
    vec3(v.x as f32, v.y as f32, v.z as f32) / ONE as f32
}

/// One directional light over a floor of ambient light, applied per
/// vertex: soft, and cheap enough to redo every frame.
#[derive(Clone, Copy)]
pub struct Light {
    /// Toward the light, unit length.
    pub direction: Vec3,
    /// How bright a surface facing away from the light still is, 0 to 1.
    pub ambient: f32,
}

impl Light {
    pub fn new(direction: Vec3, ambient: f32) -> Light {
        Light {
            direction: direction.normalize(),
            ambient,
        }
    }

    pub fn shade(self, base: [f32; 3], normal: Vec3) -> Color {
        let lit = self.ambient + (1.0 - self.ambient) * normal.dot(self.direction).max(0.0);
        Color::new(base[0] * lit, base[1] * lit, base[2] * lit, 1.0)
    }
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

pub fn vertex(position: Vec3, color: Color) -> Vertex {
    Vertex::new2(position, Vec2::ZERO, color)
}

pub fn mesh(vertices: Vec<Vertex>, indices: Vec<u16>) -> Mesh {
    assert!(indices.len() < MESH_INDICES_MAX, "one draw call");
    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// Quads gathered into one mesh, drawn in one call.
#[derive(Default)]
pub struct Quads {
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

impl Quads {
    /// Corners in order around the quad, each with its own color.
    pub fn add(&mut self, corners: [Vec3; 4], colors: [Color; 4]) {
        let first = self.vertices.len() as u16;
        for (corner, color) in corners.into_iter().zip(colors) {
            self.vertices.push(vertex(corner, color));
        }
        self.indices
            .extend_from_slice(&[first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    pub fn build(self) -> Mesh {
        mesh(self.vertices, self.indices)
    }
}

/// A grid of quads from `rows` x `columns` points, row after row.
pub fn grid_mesh(points: &[Vec3], colors: &[Color], rows: usize, columns: usize) -> Mesh {
    assert_eq!(points.len(), rows * columns);
    let vertices = points
        .iter()
        .zip(colors)
        .map(|(&p, &c)| vertex(p, c))
        .collect();
    let mut indices = Vec::new();
    for row in 0..rows - 1 {
        for column in 0..columns - 1 {
            let a = (row * columns + column) as u16;
            let b = a + columns as u16;
            indices.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    mesh(vertices, indices)
}

/// A vertical gradient over the whole screen, for behind a 3D scene.
/// Call with the default (2D) camera: it writes no depth.
pub fn draw_screen_gradient(top: Color, bottom: Color) {
    let (width, height) = (screen_width(), screen_height());
    draw_mesh(&mesh(
        vec![
            vertex(vec3(0.0, 0.0, 0.0), top),
            vertex(vec3(width, 0.0, 0.0), top),
            vertex(vec3(width, height, 0.0), bottom),
            vertex(vec3(0.0, height, 0.0), bottom),
        ],
        vec![0, 1, 2, 0, 2, 3],
    ));
}
