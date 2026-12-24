//! Flat-faced geometry built face by face: walls, roofs, frames. Each face
//! has its own vertices and normal, so edges stay sharp and every side of
//! a box catches the light differently. The houses are built this way: a
//! sampled surface (see `sdf.rs`) rounds every corner by about a grid cell.

use crate::sdf::{add, cross, dot, normalize, scale, sub, Color, Geometry, Vec3};

/// A painted mesh of flat faces (per-vertex colors, for the "painted"
/// material).
pub struct Blocks {
    geometry: Geometry,
}

/// A rectangle on a wall, in the wall's own coordinates (meters along and
/// up from its bottom-left corner seen from outside).
#[derive(Clone, Copy)]
pub struct Rect {
    pub left: f64,
    pub right: f64,
    pub bottom: f64,
    pub top: f64,
}

/// A flat wall seen from outside: `origin` is its bottom-left corner,
/// `along` points right and `up` points up (both unit length), and it is
/// `width` by `height`. Its outward normal is `along × up`.
#[derive(Clone, Copy)]
pub struct Wall {
    pub origin: Vec3,
    pub along: Vec3,
    pub up: Vec3,
    pub width: f64,
    pub height: f64,
}

impl Wall {
    pub fn normal(&self) -> Vec3 {
        cross(self.along, self.up)
    }

    /// The point `u` along, `v` up and `out` in front of the wall.
    pub fn at(&self, u: f64, v: f64, out: f64) -> Vec3 {
        add(
            add(self.origin, scale(self.along, u)),
            add(scale(self.up, v), scale(self.normal(), out)),
        )
    }
}

impl Blocks {
    pub fn new() -> Blocks {
        Blocks {
            geometry: Geometry {
                colors: Some(Vec::new()),
                ..Geometry::default()
            },
        }
    }

    pub fn finish(self) -> Geometry {
        self.geometry
    }

    /// A flat convex polygon facing `normal` (its corners in order, either
    /// way round: they are rewound to face `normal`).
    pub fn polygon(&mut self, corners: &[Vec3], normal: Vec3, color: Color) {
        assert!(corners.len() >= 3);
        let normal = normalize(normal);
        let winding = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
        let mut corners = corners.to_vec();
        if dot(winding, normal) < 0.0 {
            corners.reverse();
        }
        let g = &mut self.geometry;
        let first = u32::try_from(g.positions.len()).expect("fewer than 2^32 vertices");
        for &corner in &corners {
            g.positions.push(corner);
            g.normals.push(normal);
            g.colors.as_mut().expect("painted").push(color);
        }
        let count = u32::try_from(corners.len()).expect("a small polygon");
        for i in 1..count - 1 {
            g.indices.extend([first, first + i, first + i + 1]);
        }
    }

    /// A box between two opposite corners, all six faces.
    pub fn cuboid(&mut self, min: Vec3, max: Vec3, color: Color) {
        self.cuboid_open(min, max, color, [true; 6]);
    }

    /// A box with only some faces: -X, +X, -Y, +Y, -Z, +Z.
    pub fn cuboid_open(&mut self, min: Vec3, max: Vec3, color: Color, faces: [bool; 6]) {
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            for (side, value) in [(0, min[axis]), (1, max[axis])] {
                if !faces[axis * 2 + side] {
                    continue;
                }
                let corner = |da: f64, db: f64| {
                    let mut p = [0.0; 3];
                    p[axis] = value;
                    p[a] = da;
                    p[b] = db;
                    p
                };
                let mut normal = [0.0; 3];
                normal[axis] = if side == 0 { -1.0 } else { 1.0 };
                self.polygon(
                    &[
                        corner(min[a], min[b]),
                        corner(max[a], min[b]),
                        corner(max[a], max[b]),
                        corner(min[a], max[b]),
                    ],
                    normal,
                    color,
                );
            }
        }
    }

    /// A box on a wall: `rect` on its face, from `back` to `front` meters
    /// out of it (negative is into it).
    pub fn on_wall(&mut self, wall: &Wall, rect: Rect, back: f64, front: f64, color: Color) {
        let corners = |out: f64| {
            [
                wall.at(rect.left, rect.bottom, out),
                wall.at(rect.right, rect.bottom, out),
                wall.at(rect.right, rect.top, out),
                wall.at(rect.left, rect.top, out),
            ]
        };
        let (b, f) = (corners(back), corners(front));
        let n = wall.normal();
        self.polygon(&f, n, color);
        let sides = [
            (0, 1, scale(wall.up, -1.0)),
            (1, 2, wall.along),
            (2, 3, wall.up),
            (3, 0, scale(wall.along, -1.0)),
        ];
        for (i, j, normal) in sides {
            self.polygon(&[b[i], b[j], f[j], f[i]], normal, color);
        }
    }

    /// The face of a wall with rectangular openings.
    /// Each opening is a recess `depth` deep with `inside` at its back,
    /// its sides in `reveal`.
    pub fn wall_with_openings(
        &mut self,
        wall: &Wall,
        openings: &[(Rect, Color)],
        depth: f64,
        color: Color,
        reveal: Color,
    ) {
        let (width, height) = (wall.width, wall.height);
        let mut us = vec![0.0, width];
        let mut vs = vec![0.0, height];
        for (r, _) in openings {
            assert!(0.0 <= r.left && r.left < r.right && r.right <= width);
            assert!(0.0 <= r.bottom && r.bottom < r.top && r.top <= height);
            us.extend([r.left, r.right]);
            vs.extend([r.bottom, r.top]);
        }
        for list in [&mut us, &mut vs] {
            list.sort_by(f64::total_cmp);
            list.dedup();
        }
        let n = wall.normal();
        for u in us.windows(2) {
            for v in vs.windows(2) {
                let (cu, cv) = ((u[0] + u[1]) * 0.5, (v[0] + v[1]) * 0.5);
                let open = openings
                    .iter()
                    .any(|(r, _)| r.left < cu && cu < r.right && r.bottom < cv && cv < r.top);
                if !open {
                    self.polygon(
                        &[
                            wall.at(u[0], v[0], 0.0),
                            wall.at(u[1], v[0], 0.0),
                            wall.at(u[1], v[1], 0.0),
                            wall.at(u[0], v[1], 0.0),
                        ],
                        n,
                        color,
                    );
                }
            }
        }
        for &(r, inside) in openings {
            let corner = |u: f64, v: f64, out: f64| wall.at(u, v, out);
            let sides = [
                // Bottom, right, top, left: each faces into the opening.
                ((r.left, r.bottom), (r.right, r.bottom), wall.up),
                (
                    (r.right, r.bottom),
                    (r.right, r.top),
                    scale(wall.along, -1.0),
                ),
                ((r.right, r.top), (r.left, r.top), scale(wall.up, -1.0)),
                ((r.left, r.top), (r.left, r.bottom), wall.along),
            ];
            for ((u0, v0), (u1, v1), normal) in sides {
                self.polygon(
                    &[
                        corner(u0, v0, 0.0),
                        corner(u1, v1, 0.0),
                        corner(u1, v1, -depth),
                        corner(u0, v0, -depth),
                    ],
                    normal,
                    reveal,
                );
            }
            self.polygon(
                &[
                    corner(r.left, r.bottom, -depth),
                    corner(r.right, r.bottom, -depth),
                    corner(r.right, r.top, -depth),
                    corner(r.left, r.top, -depth),
                ],
                n,
                inside,
            );
        }
    }

    /// A slab between two quads (`low` and the same corners raised by
    /// `lift`), every face flat: a roof panel.
    pub fn raised(&mut self, low: [Vec3; 4], lift: Vec3, top: Color, under: Color, edge: Color) {
        let high = low.map(|p| add(p, lift));
        let up = cross(sub(low[1], low[0]), sub(low[3], low[0]));
        let up = if dot(up, lift) < 0.0 {
            scale(up, -1.0)
        } else {
            up
        };
        self.polygon(&high, up, top);
        self.polygon(&low, scale(up, -1.0), under);
        let center = scale(low.iter().fold([0.0; 3], |s, &p| add(s, p)), 0.25);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let side = cross(sub(low[j], low[i]), lift);
            let middle = scale(add(low[i], low[j]), 0.5);
            let side = if dot(side, sub(middle, center)) < 0.0 {
                scale(side, -1.0)
            } else {
                side
            };
            self.polygon(&[low[i], low[j], high[j], high[i]], side, edge);
        }
    }
}
