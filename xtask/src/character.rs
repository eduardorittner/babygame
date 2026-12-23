//! The player model: a black kitten with pink markings and a flower crown
//! (an original design).
//!
//! glTF conventions: meters, +Y up, she faces +Z, and her left is +X. Each
//! part's origin sits at its joint, so the game swings a limb by rotating
//! its part around its own origin:
//!
//! ```text
//! character
//!   body        torso, origin at the feet
//!   head        origin at the neck: head, muzzle, ears, face, flowers
//!   leg_left    origin at the hip, the limb hangs down -Y
//!   leg_right
//!   arm_left    origin at the shoulder
//!   arm_right
//!   tail        origin at the base of the tail
//! ```
//!
//! Each body part is one smooth surface (see `sdf.rs`), so a paw grows out
//! of its arm and the ears out of the head with no seams. Only small details
//! (eye shines, nose, mouth, flowers) are separate pieces on top.

use std::rc::Rc;

use crate::sdf::{
    add, cos, ellipsoid, mesh, normalize, paint, plane_below, raycast, round_cone, scale, sin,
    smooth_union, squash, sub, tilted, union, Color, Field, Geometry, Vec3, PI,
};

/// Material names and their base colors, linear RGB as glTF expects.
/// "painted" is white: those primitives carry per-vertex colors (COLOR_0).
pub const MATERIALS: [(&str, Color); 7] = [
    ("painted", [1.0, 1.0, 1.0]),
    ("nose", [0.92, 0.22, 0.42]),
    ("shine", [1.0, 1.0, 1.0]),
    ("mouth", [0.20, 0.06, 0.06]),
    ("petal_pink", [1.00, 0.55, 0.70]),
    ("petal_white", [1.00, 0.96, 0.94]),
    ("flower_center", [1.00, 0.75, 0.10]),
];

/// Black fur, drawn as a soft charcoal the way cartoons draw black cats, so
/// the pure black outline (see `render.rs` in the game) shows on top of it.
const FUR: Color = [0.075, 0.066, 0.095];
/// Her markings (left ear, top of the head): a rosy pink.
const PATCH: Color = [0.95, 0.30, 0.50];
/// Muzzle, belly, inner ears, paws, tail tip.
const LIGHT_PINK: Color = [1.00, 0.62, 0.72];
/// Around the eyes, so they show up against the black fur.
const EYE_RING: Color = [1.00, 0.80, 0.86];
const PUPIL: Color = [0.02, 0.015, 0.03];
/// The cartoon outline's color, for the lines painted on (ear creases).
const INK: Color = [0.0, 0.0, 0.0];
/// How wide a painted ink line is, in meters, along the surface.
const INK_LINE: f64 = 0.013;

/// Mesh resolution: the edge of a sampling grid cell, in meters. Thin parts
/// need a finer grid to stay round.
const STEP_LARGE: f64 = 0.04;
const STEP_SMALL: f64 = 0.025;

pub struct Part {
    pub name: &'static str,
    pub translation: Vec3,
    /// (material, geometry) pairs.
    pub pieces: Vec<(&'static str, Geometry)>,
}

pub fn parts() -> Vec<Part> {
    let leg = leg_pieces();
    vec![
        Part {
            name: "body",
            translation: [0.0, 0.0, 0.0],
            pieces: body_pieces(),
        },
        Part {
            name: "head",
            translation: [0.0, 0.54, 0.0],
            pieces: head_pieces(),
        },
        Part {
            name: "leg_left",
            translation: [0.1, 0.2, 0.0],
            pieces: leg.clone(),
        },
        Part {
            name: "leg_right",
            translation: [-0.1, 0.2, 0.0],
            pieces: leg,
        },
        Part {
            name: "arm_left",
            translation: [0.17, 0.48, 0.0],
            pieces: arm_pieces(1.0),
        },
        Part {
            name: "arm_right",
            translation: [-0.17, 0.48, 0.0],
            pieces: arm_pieces(-1.0),
        },
        Part {
            name: "tail",
            translation: [0.0, 0.22, -0.16],
            pieces: tail_pieces(),
        },
    ]
}

/// A small UV ellipsoid, for details that sit on top of the surface.
fn sphere(center: Vec3, radii: Vec3, rings: u32, segments: u32) -> Geometry {
    let mut g = Geometry::default();
    for ring in 0..=rings {
        let polar = PI * f64::from(ring) / f64::from(rings);
        for segment in 0..=segments {
            let azimuth = 2.0 * PI * f64::from(segment) / f64::from(segments);
            let n = [
                sin(polar) * sin(azimuth),
                cos(polar),
                sin(polar) * cos(azimuth),
            ];
            g.positions.push([
                center[0] + n[0] * radii[0],
                center[1] + n[1] * radii[1],
                center[2] + n[2] * radii[2],
            ]);
            let gradient = [n[0] / radii[0], n[1] / radii[1], n[2] / radii[2]];
            g.normals.push(normalize(gradient));
        }
    }
    let stride = segments + 1;
    for ring in 0..rings {
        for segment in 0..segments {
            let a = ring * stride + segment;
            let b = a + stride;
            g.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    g
}

fn merge(geometries: Vec<Geometry>) -> Geometry {
    let mut merged = Geometry::default();
    for g in geometries {
        assert!(g.colors.is_none(), "merge only unpainted details");
        let offset = u32::try_from(merged.positions.len()).expect("fewer than 2^32 vertices");
        merged.positions.extend(g.positions);
        merged.normals.extend(g.normals);
        merged.indices.extend(g.indices.iter().map(|i| i + offset));
    }
    merged
}

// --------------------------------------------------------------------- head
// Relative to the neck.

pub const HEAD_CENTER: Vec3 = [0.0, 0.3, 0.0];
/// The character's left is +X in glTF.
pub const EYES: [(f64, f64); 2] = [(0.15, 0.33), (-0.15, 0.33)];
const PUPIL_RADII: (f64, f64) = (0.062, 0.078);
/// The ring around each eye: a little bigger than the pupil, same shape.
const EYE_RING_RADII: (f64, f64) = (0.084, 0.104);

fn muzzle() -> Field {
    ellipsoid([0.0, 0.2, 0.24], [0.17, 0.11, 0.11])
}

/// A soft triangle tilted outward: a rounded cone, flattened front to back.
fn ear(side: f64, shrink: f64, forward: f64) -> Field {
    let base = [0.24 * side, 0.5, -0.02 + forward];
    let tip = [base[0], base[1] + 0.15, base[2]];
    let cone = round_cone(base, tip, 0.12 - shrink, 0.05 - shrink * 0.5);
    tilted(squash(cone, [1.0, 1.0, 0.7]), -0.42 * side, base)
}

fn skull() -> Field {
    smooth_union(
        0.06,
        vec![ellipsoid(HEAD_CENTER, [0.4, 0.34, 0.34]), muzzle()],
    )
}

pub fn head() -> Field {
    smooth_union(0.05, vec![skull(), ear(1.0, 0.0, 0.0), ear(-1.0, 0.0, 0.0)])
}

/// The crease where an ear grows out of the head: a band of the surface
/// just outside the skull, next to the ear. The outline pass only draws
/// where a shape's edge stands clear of what is behind it, which misses
/// this smooth join; without the line, a black ear melts into the black
/// head when seen from above.
fn ear_crease(side: f64) -> Field {
    let (skull, ear) = (skull(), ear(side, 0.0, 0.0));
    Rc::new(move |p| {
        let above_skull = skull(p);
        (above_skull - INK_LINE)
            .max(0.002 - above_skull)
            .max(ear(p) - 0.03)
    })
}

/// An ellipse on the face as seen from the front, projected straight back
/// onto the head. Measured in the face's plane rather than in 3D, so a
/// pupil and its ring stay concentric even where the head curves away
/// toward the sides (3D shapes there shift, and her eyes looked crossed).
fn face_ellipse(x: f64, y: f64, (rx, ry): (f64, f64)) -> Field {
    Rc::new(move |p| {
        if p[2] < 0.1 {
            return 1.0;
        }
        let (dx, dy) = ((p[0] - x) / rx, (p[1] - y) / ry);
        ((dx * dx + dy * dy).sqrt() - 1.0) * rx.min(ry)
    })
}

fn head_pieces() -> Vec<(&'static str, Geometry)> {
    let head = head();
    let surface = mesh(&head, [-0.5, -0.1, -0.42], [0.5, 0.82, 0.45], STEP_LARGE);
    let muzzle = muzzle();
    let left_ear = ear(1.0, 0.0, 0.0);
    let mut regions: Vec<(Field, Color)> = Vec::new();
    regions.extend(EYES.map(|(x, y)| (face_ellipse(x, y, PUPIL_RADII), PUPIL)));
    regions.extend(EYES.map(|(x, y)| (face_ellipse(x, y, EYE_RING_RADII), EYE_RING)));
    regions.extend([(ear_crease(1.0), INK), (ear_crease(-1.0), INK)]);
    regions.extend([
        // Inner ears: a smaller ear pushed forward shows only in front.
        (ear(1.0, 0.045, 0.05), LIGHT_PINK),
        (ear(-1.0, 0.045, 0.05), LIGHT_PINK),
        (Rc::new(move |p| muzzle(p) - 0.012) as Field, LIGHT_PINK),
        (
            Rc::new(move |p: Vec3| {
                if p[1] > 0.47 {
                    left_ear(p) - 0.015
                } else {
                    1.0
                }
            }) as Field,
            PATCH,
        ),
        (ellipsoid([-0.12, 0.6, -0.14], [0.17, 0.12, 0.17]), PATCH),
    ]);
    let mut pieces = vec![("painted", paint(&head, surface, &regions, FUR))];
    pieces.extend(face_details(&head));
    pieces.extend(flower_crown(&head));
    pieces
}

/// The point of the head's surface straight in front of (x, y).
fn on_face(head: &Field, x: f64, y: f64) -> Vec3 {
    raycast(head, [x, y, 0.8], [0.0, 0.0, -1.0])
}

fn face_details(head: &Field) -> Vec<(&'static str, Geometry)> {
    let shines = EYES
        .iter()
        .map(|&(x, y)| {
            let spot = on_face(head, x + 0.022, y + 0.03);
            sphere(
                [spot[0], spot[1], spot[2] + 0.004],
                [0.022, 0.022, 0.01],
                4,
                8,
            )
        })
        .collect();
    let nose = on_face(head, 0.0, 0.255);
    let mut beads = Vec::new();
    for side in [-1.0, 1.0] {
        for step in 0..7 {
            let t = f64::from(step) / 6.0;
            let x = side * 0.055 * t;
            let y = 0.185 - 0.022 * sin(PI * t);
            beads.push(sphere(on_face(head, x, y), [0.011, 0.011, 0.008], 3, 5));
        }
    }
    vec![
        ("shine", merge(shines)),
        (
            "nose",
            sphere([0.0, nose[1], nose[2]], [0.038, 0.026, 0.022], 5, 10),
        ),
        ("mouth", merge(beads)),
    ]
}

/// A band of flowers across the top of the head, in front of the ears,
/// alternating pink and white.
fn flower_crown(head: &Field) -> Vec<(&'static str, Geometry)> {
    const COUNT: u32 = 7;
    let (mut pink, mut white, mut centers) = (Vec::new(), Vec::new(), Vec::new());
    for index in 0..COUNT {
        let angle = PI * (-0.42 + 0.84 * f64::from(index) / f64::from(COUNT - 1));
        let direction = [sin(angle) * 0.6, 0.75, cos(angle) * 0.6];
        let point = raycast(
            head,
            add(HEAD_CENTER, scale(normalize(direction), 0.9)),
            scale(direction, -1.0),
        );
        let normal = normalize(sub(point, HEAD_CENTER));
        let side = normalize([normal[2], 0.0, -normal[0]]);
        let up = crate::sdf::cross(normal, side);
        let petals = if index.is_multiple_of(2) {
            &mut pink
        } else {
            &mut white
        };
        for petal in 0..5 {
            let a = 2.0 * PI * f64::from(petal) / 5.0;
            let spot: Vec3 = std::array::from_fn(|i| {
                let offset = 0.042 * (cos(a) * side[i] + sin(a) * up[i]);
                point[i] + offset + normal[i] * 0.012
            });
            petals.push(sphere(spot, [0.03, 0.03, 0.03], 4, 8));
        }
        let center: Vec3 = std::array::from_fn(|i| point[i] + normal[i] * 0.03);
        centers.push(sphere(center, [0.024, 0.024, 0.024], 4, 8));
    }
    vec![
        ("petal_pink", merge(pink)),
        ("petal_white", merge(white)),
        ("flower_center", merge(centers)),
    ]
}

// --------------------------------------------------------------------- body
// Relative to the feet.

pub fn body() -> Field {
    ellipsoid([0.0, 0.34, 0.0], [0.21, 0.25, 0.19])
}

fn body_pieces() -> Vec<(&'static str, Geometry)> {
    let body = body();
    let surface = mesh(
        &body,
        [-0.26, 0.04, -0.24],
        [0.26, 0.64, 0.24],
        STEP_LARGE * 0.9,
    );
    let regions = [(ellipsoid([0.0, 0.3, 0.2], [0.14, 0.17, 0.12]), LIGHT_PINK)];
    vec![("painted", paint(&body, surface, &regions, FUR))]
}

// -------------------------------------------------------------------- limbs
// Relative to the joint; limbs hang down -Y.

/// Short, stubby legs: hip to sole is 0.21.
pub fn leg() -> Field {
    smooth_union(
        0.05,
        vec![
            round_cone([0.0, 0.0, 0.0], [0.0, -0.11, 0.0], 0.075, 0.07),
            ellipsoid([0.0, -0.15, 0.035], [0.085, 0.06, 0.105]),
        ],
    )
}

fn leg_pieces() -> Vec<(&'static str, Geometry)> {
    let leg = leg();
    let surface = mesh(&leg, [-0.12, -0.24, -0.12], [0.12, 0.1, 0.18], STEP_SMALL);
    let regions = [(plane_below(-0.1), LIGHT_PINK)];
    vec![("painted", paint(&leg, surface, &regions, FUR))]
}

/// A tapered arm angled out from the body, ending in a flat paw held level,
/// palm to the ground, whatever the arm's angle. Returns the arm and the
/// paw's center.
pub fn arm(side: f64) -> (Field, Vec3) {
    const TILT: f64 = 0.35;
    const LENGTH: f64 = 0.16;
    let upper = tilted(
        round_cone([0.0, 0.0, 0.0], [0.0, -LENGTH, 0.0], 0.065, 0.052),
        TILT * side,
        [0.0, 0.0, 0.0],
    );
    // The end of the tilted arm, where the paw sits.
    let wrist = [side * LENGTH * sin(TILT), -LENGTH * cos(TILT), 0.0];
    let paw_center = [wrist[0] + side * 0.01, wrist[1] - 0.03, 0.015];
    let paw = ellipsoid(paw_center, [0.075, 0.045, 0.082]);
    (smooth_union(0.04, vec![upper, paw]), paw_center)
}

fn arm_pieces(side: f64) -> Vec<(&'static str, Geometry)> {
    let (arm, paw_center) = arm(side);
    let surface = mesh(&arm, [-0.2, -0.3, -0.12], [0.2, 0.1, 0.14], STEP_SMALL);
    // A level cuff, so the pink paw reads as flat and horizontal.
    let cuff = plane_below(paw_center[1] + 0.025);
    vec![("painted", paint(&arm, surface, &[(cuff, LIGHT_PINK)], FUR))]
}

// --------------------------------------------------------------------- tail
// Relative to the base of the tail.

/// Out behind her, up, and curling to her left at the tip: (point, radius).
fn tail_points() -> Vec<(Vec3, f64)> {
    const COUNT: u32 = 12;
    (0..COUNT)
        .map(|index| {
            let t = f64::from(index) / f64::from(COUNT - 1);
            let y = 0.34 * t + 0.05 * sin(PI * t * 2.0);
            let z = -0.3 * sin(PI * 0.7 * t) - 0.02;
            let x = 0.13 * sin(PI * 1.3 * t);
            ([x, y, z], 0.058 - 0.02 * t)
        })
        .collect()
}

fn tail_pieces() -> Vec<(&'static str, Geometry)> {
    let points = tail_points();
    let tail = union(
        points
            .windows(2)
            .map(|w| round_cone(w[0].0, w[1].0, w[0].1, w[1].1))
            .collect(),
    );
    let surface = mesh(&tail, [-0.2, -0.1, -0.42], [0.25, 0.5, 0.1], STEP_SMALL);
    let tip = points.last().expect("the tail has points").0;
    let regions = [(ellipsoid(tip, [0.09, 0.09, 0.09]), LIGHT_PINK)];
    vec![("painted", paint(&tail, surface, &regions, FUR))]
}
