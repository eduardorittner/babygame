//! Smooth meshes from signed distance functions (SDFs).
//!
//! An SDF maps a point to its signed distance from a surface: negative
//! inside, positive outside. Shapes are built by combining simple SDFs
//! (ellipsoids, rounded cones) with a *smooth* union, which melts them
//! together with a soft fillet instead of leaving a seam where they meet.
//!
//! [`mesh`] turns an SDF into triangles (surface nets), snaps the vertices
//! onto the true surface, and takes normals from the SDF's gradient, so the
//! shading is smooth even at low resolution.
//!
//! [`paint`] gives the mesh crisp color regions: the triangles a region's
//! border crosses are split finer, then cut exactly along the border, so two
//! colors meet in a clean curve instead of blending across a triangle.
//!
//! The output must be the same bytes on every machine (`./scripts/check.sh`
//! verifies it on CI's Linux). So the math here uses only `+ - * /` and
//! `sqrt`, which IEEE 754 rounds the same everywhere, and never `f64::sin`,
//! `f64::cos` or `powf`: those come from each platform's math library and
//! can differ in the last bit, enough to move a vertex. Use [`sin`] and
//! [`cos`] from this module. Hash maps here are only looked up, never
//! iterated, so their random order never reaches the output.

use std::collections::HashMap;
use std::rc::Rc;

pub type Vec3 = [f64; 3];
pub type Color = [f64; 3];
pub type Triangle = [Vec3; 3];
/// A signed distance field, or a region: negative inside.
pub type Field = Rc<dyn Fn(Vec3) -> f64>;

pub const PI: f64 = std::f64::consts::PI;

// ------------------------------------------------------------ portable math

const TAYLOR_TERMS: u32 = 24;

/// `sin` with only `+ - * /`: the same result on every platform.
pub fn sin(x: f64) -> f64 {
    let turns = (x / (2.0 * PI)).round_ties_even();
    let x = x - turns * (2.0 * PI);
    let mut term = x;
    let mut total = x;
    for n in 1..TAYLOR_TERMS {
        let n = f64::from(n);
        term = -term * x * x / ((2.0 * n) * (2.0 * n + 1.0));
        total += term;
    }
    total
}

pub fn cos(x: f64) -> f64 {
    sin(x + PI / 2.0)
}

fn square(x: f64) -> f64 {
    x * x
}

// ------------------------------------------------------------------ vectors

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

pub fn normalize(a: Vec3) -> Vec3 {
    let l = length(a);
    assert!(l > 0.0, "cannot normalize a zero vector");
    scale(a, 1.0 / l)
}

fn rotate_z(p: Vec3, cos_angle: f64, sin_angle: f64) -> Vec3 {
    [
        p[0] * cos_angle - p[1] * sin_angle,
        p[0] * sin_angle + p[1] * cos_angle,
        p[2],
    ]
}

/// A hashable key for a point. `+ 0.0` turns -0.0 into 0.0, so the two
/// zeros, which compare equal, are also the same key.
fn key(p: Vec3) -> [u64; 3] {
    p.map(|v| (v + 0.0).to_bits())
}

/// The two points in a fixed order, so an edge has one key whichever
/// triangle it is seen from.
fn ordered(p: Vec3, q: Vec3) -> (Vec3, Vec3) {
    for axis in 0..3 {
        if p[axis] < q[axis] {
            return (p, q);
        }
        if p[axis] > q[axis] {
            return (q, p);
        }
    }
    (q, p)
}

fn edge_key(p: Vec3, q: Vec3) -> ([u64; 3], [u64; 3]) {
    let (a, b) = ordered(p, q);
    (key(a), key(b))
}

// --------------------------------------------------------------- primitives

/// Approximate distance to an ellipsoid (exact sign, smooth field).
pub fn ellipsoid(center: Vec3, radii: Vec3) -> Field {
    let [rx, ry, rz] = radii;
    assert!(rx > 0.0 && ry > 0.0 && rz > 0.0);
    Rc::new(move |p| {
        let (x, y, z) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
        let k0 = (square(x / rx) + square(y / ry) + square(z / rz)).sqrt();
        let k1 = (square(x / (rx * rx)) + square(y / (ry * ry)) + square(z / (rz * rz))).sqrt();
        if k1 == 0.0 {
            return -rx.min(ry).min(rz);
        }
        k0 * (k0 - 1.0) / k1
    })
}

/// A capsule whose two ends have different radii, from `a` to `b`.
pub fn round_cone(a: Vec3, b: Vec3, radius_a: f64, radius_b: f64) -> Field {
    let ba = sub(b, a);
    let l2 = dot(ba, ba);
    assert!(l2 > 0.0, "a round cone needs two distinct ends");
    let rr = radius_a - radius_b;
    let a2 = l2 - rr * rr;
    let il2 = 1.0 / l2;
    let sign_rr = if rr > 0.0 {
        1.0
    } else if rr < 0.0 {
        -1.0
    } else {
        0.0
    };
    Rc::new(move |p| {
        let pa = sub(p, a);
        let y = dot(pa, ba);
        let z = y - l2;
        let xv = sub(scale(pa, l2), scale(ba, y));
        let x2 = dot(xv, xv);
        let y2 = y * y * l2;
        let z2 = z * z * l2;
        let k = sign_rr * rr * rr * x2;
        let sign_z = if z > 0.0 { 1.0 } else { -1.0 };
        if sign_z * a2 * z2 > k {
            return (x2 + z2).sqrt() * il2 - radius_b;
        }
        let sign_y = if y > 0.0 { 1.0 } else { -1.0 };
        if sign_y * a2 * y2 < k {
            return (x2 + y2).sqrt() * il2 - radius_a;
        }
        ((x2 * a2 * il2).sqrt() + y * rr) * il2 - radius_a
    })
}

/// Union with a rounded fillet of about `k` meters where shapes meet.
pub fn smooth_union(k: f64, fields: Vec<Field>) -> Field {
    assert!(k > 0.0 && !fields.is_empty());
    Rc::new(move |p| {
        let mut result = fields[0](p);
        for other in &fields[1..] {
            let d = other(p);
            let h = (k - (result - d).abs()).max(0.0) / k;
            result = result.min(d) - h * h * k * 0.25;
        }
        result
    })
}

/// The closest of several shapes, with no fillet.
pub fn union(fields: Vec<Field>) -> Field {
    assert!(!fields.is_empty());
    Rc::new(move |p| {
        let mut result = fields[0](p);
        for other in &fields[1..] {
            result = result.min(other(p));
        }
        result
    })
}

/// Scales a shape by `factors`. The field is then only approximately a
/// distance, which is fine for meshing and painting.
pub fn squash(field: Field, factors: Vec3) -> Field {
    let smallest = factors[0].min(factors[1]).min(factors[2]);
    Rc::new(move |p| field([p[0] / factors[0], p[1] / factors[1], p[2] / factors[2]]) * smallest)
}

/// Rotates a shape by `angle` radians around the Z axis through `pivot`.
pub fn tilted(field: Field, angle: f64, pivot: Vec3) -> Field {
    let (c, s) = (cos(-angle), sin(-angle));
    Rc::new(move |p| field(add(rotate_z(sub(p, pivot), c, s), pivot)))
}

/// A region: everything below y = `height`.
pub fn plane_below(height: f64) -> Field {
    Rc::new(move |p| p[1] - height)
}

// ------------------------------------------------------------------ meshing

const GRADIENT_STEP: f64 = 1e-4;
const PROJECTION_STEPS: u32 = 3;

pub fn gradient(field: &Field, p: Vec3) -> Vec3 {
    let e = GRADIENT_STEP;
    [
        field([p[0] + e, p[1], p[2]]) - field([p[0] - e, p[1], p[2]]),
        field([p[0], p[1] + e, p[2]]) - field([p[0], p[1] - e, p[2]]),
        field([p[0], p[1], p[2] + e]) - field([p[0], p[1], p[2] - e]),
    ]
}

/// Moves `p` onto the surface (a few Newton steps along the gradient).
pub fn project(field: &Field, mut p: Vec3) -> Vec3 {
    for _ in 0..PROJECTION_STEPS {
        let g = gradient(field, p);
        let g2 = dot(g, g);
        if g2 == 0.0 {
            break;
        }
        // The finite difference spans 2e, so the slope is g / (2e).
        p = sub(p, scale(g, field(p) * 2.0 * GRADIENT_STEP / g2));
    }
    p
}

/// Surface nets: one vertex per grid cell the surface crosses, one quad per
/// grid edge it crosses. Triangles are wound counter-clockwise seen from
/// outside.
pub fn mesh(field: &Field, bounds_min: Vec3, bounds_max: Vec3, step: f64) -> Vec<Triangle> {
    assert!(step > 0.0);
    let counts: [usize; 3] = std::array::from_fn(|axis| {
        ((bounds_max[axis] - bounds_min[axis]) / step).ceil() as usize + 1
    });
    let [nx, ny, nz] = counts;
    assert!(
        nx * ny * nz <= 1 << 22,
        "the grid is too fine for its bounds"
    );
    let point = |g: [usize; 3]| -> Vec3 {
        std::array::from_fn(|axis| bounds_min[axis] + g[axis] as f64 * step)
    };
    let at = |g: [usize; 3]| (g[0] * ny + g[1]) * nz + g[2];

    let mut values = vec![0.0; nx * ny * nz];
    for i in 0..nx {
        for j in 0..ny {
            for k in 0..nz {
                let value = field(point([i, j, k]));
                let edge = i == 0 || i == nx - 1 || j == 0 || j == ny - 1 || k == 0 || k == nz - 1;
                assert!(
                    !(edge && value < 0.0),
                    "the shape touches the edge of its bounds"
                );
                values[at([i, j, k])] = value;
            }
        }
    }

    let corners: Vec<[usize; 3]> = (0..8).map(|c| [c >> 2 & 1, c >> 1 & 1, c & 1]).collect();
    let mut cell_edges = Vec::new();
    for u in 0..8 {
        for v in u + 1..8 {
            let distance: usize = (0..3).map(|d| corners[u][d].abs_diff(corners[v][d])).sum();
            if distance == 1 {
                cell_edges.push((u, v));
            }
        }
    }

    let cells = |g: [usize; 3]| (g[0] * (ny - 1) + g[1]) * (nz - 1) + g[2];
    let mut vertices: Vec<Option<Vec3>> = vec![None; (nx - 1) * (ny - 1) * (nz - 1)];
    for i in 0..nx - 1 {
        for j in 0..ny - 1 {
            for k in 0..nz - 1 {
                let cell: Vec<[usize; 3]> = corners
                    .iter()
                    .map(|c| [i + c[0], j + c[1], k + c[2]])
                    .collect();
                let signs: Vec<bool> = cell.iter().map(|&g| values[at(g)] < 0.0).collect();
                if signs.iter().all(|&s| s) || !signs.iter().any(|&s| s) {
                    continue;
                }
                let mut total = [0.0; 3];
                let mut count = 0;
                for &(u, v) in &cell_edges {
                    if signs[u] != signs[v] {
                        let (fu, fv) = (values[at(cell[u])], values[at(cell[v])]);
                        let t = fu / (fu - fv);
                        let (pu, pv) = (point(cell[u]), point(cell[v]));
                        total = add(total, add(pu, scale(sub(pv, pu), t)));
                        count += 1;
                    }
                }
                vertices[cells([i, j, k])] =
                    Some(project(field, scale(total, 1.0 / f64::from(count))));
            }
        }
    }

    let vertex = |g: [isize; 3]| -> Option<Vec3> {
        let inside = g[0] >= 0
            && g[1] >= 0
            && g[2] >= 0
            && (g[0] as usize) < nx - 1
            && (g[1] as usize) < ny - 1
            && (g[2] as usize) < nz - 1;
        if !inside {
            return None;
        }
        vertices[cells(g.map(|v| v as usize))]
    };

    let mut triangles = Vec::new();
    for i in 0..nx {
        for j in 0..ny {
            for k in 0..nz {
                let here = [i, j, k];
                for axis in 0..3 {
                    let mut other = here;
                    other[axis] += 1;
                    if other[axis] >= counts[axis] {
                        continue;
                    }
                    if (values[at(here)] < 0.0) == (values[at(other)] < 0.0) {
                        continue;
                    }
                    let (a1, a2) = match axis {
                        0 => (1, 2),
                        1 => (0, 2),
                        _ => (0, 1),
                    };
                    let quad: Vec<Option<Vec3>> = [(0, 0), (1, 0), (1, 1), (0, 1)]
                        .iter()
                        .map(|&(d1, d2)| {
                            let mut g = here.map(|v| v as isize);
                            g[a1] -= d1;
                            g[a2] -= d2;
                            vertex(g)
                        })
                        .collect();
                    let [Some(q0), Some(q1), Some(q2), Some(q3)] = quad[..] else {
                        continue;
                    };
                    triangles.push(orient(field, [q0, q1, q2]));
                    triangles.push(orient(field, [q0, q2, q3]));
                }
            }
        }
    }
    triangles
}

fn centroid(t: Triangle) -> Vec3 {
    scale(add(add(t[0], t[1]), t[2]), 1.0 / 3.0)
}

/// Winds the triangle so its face normal points out of the shape.
fn orient(field: &Field, t: Triangle) -> Triangle {
    let [a, b, c] = t;
    let n = cross(sub(b, a), sub(c, a));
    if dot(n, gradient(field, centroid(t))) >= 0.0 {
        t
    } else {
        [a, c, b]
    }
}

// ----------------------------------------------------------------- painting

/// Each level halves the triangles along borders: 3 cm becomes 1.5 cm.
const BORDER_REFINE_LEVELS: u32 = 1;
const BISECTION_STEPS: u32 = 24;

/// Splits the triangles that color borders cross into smaller ones, so the
/// borders are smooth curves without spending detail everywhere else.
///
/// Each level halves every edge a border crosses. Neighbors are split along
/// the same edges (one, two or three of them per triangle), so the mesh
/// stays watertight: no cracks or T-junctions.
fn refine(
    field: &Field,
    mut triangles: Vec<Triangle>,
    regions: &[(Field, Color)],
) -> Vec<Triangle> {
    for _ in 0..BORDER_REFINE_LEVELS {
        let mut midpoints: HashMap<([u64; 3], [u64; 3]), Option<Vec3>> = HashMap::new();
        let mut midpoint = |p: Vec3, q: Vec3| -> Option<Vec3> {
            *midpoints.entry(edge_key(p, q)).or_insert_with(|| {
                let (a, b) = ordered(p, q);
                // Only edges a border crosses: a field can stay near zero
                // over a whole area (the muzzle is part of the head's
                // surface), so "close to zero" would refine far more.
                let crossed = regions
                    .iter()
                    .any(|(region, _)| (region(a) < 0.0) != (region(b) < 0.0));
                crossed.then(|| project(field, scale(add(a, b), 0.5)))
            })
        };
        let mut result = Vec::with_capacity(triangles.len() * 2);
        for [a, b, c] in triangles {
            let mids = [midpoint(a, b), midpoint(b, c), midpoint(c, a)];
            let corners = [a, b, c];
            let split = mids.iter().filter(|m| m.is_some()).count();
            match (split, mids) {
                (0, _) => result.push([a, b, c]),
                (3, [Some(ab), Some(bc), Some(ca)]) => {
                    result.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
                }
                _ => {
                    // Rotate so the pattern starts at a fixed corner, keeping
                    // the winding.
                    let shift = (0..3)
                        .find(|&s| match split {
                            1 => mids[s].is_some(),
                            _ => mids[s].is_some() && mids[(s + 1) % 3].is_some(),
                        })
                        .expect("a split triangle has a first split edge");
                    let v = |i: usize| corners[(shift + i) % 3];
                    let m = |i: usize| mids[(shift + i) % 3].expect("checked above");
                    if split == 1 {
                        result.extend([[v(0), m(0), v(2)], [m(0), v(1), v(2)]]);
                    } else {
                        result.extend([[v(0), m(0), v(2)], [m(0), v(1), m(1)], [m(0), m(1), v(2)]]);
                    }
                }
            }
        }
        triangles = result;
    }
    triangles
}

/// The point on the surface between `p` and `q`, which are on opposite
/// sides of the region's border, where the region's field is exactly zero.
/// Found by bisection, so every border vertex lies on the true curve.
fn border_point(field: &Field, region: &Field, p: Vec3, q: Vec3) -> Vec3 {
    let (mut inside, mut outside) = if region(p) < 0.0 { (p, q) } else { (q, p) };
    for _ in 0..BISECTION_STEPS {
        let middle = project(field, scale(add(inside, outside), 0.5));
        if region(middle) < 0.0 {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    project(field, scale(add(inside, outside), 0.5))
}

/// Cuts every triangle the border of `region` crosses along that border,
/// keeping the pieces on the surface.
fn cut(field: &Field, triangles: Vec<Triangle>, region: &Field) -> Vec<Triangle> {
    // The two triangles that share an edge are cut at exactly the same point.
    let mut crossings: HashMap<([u64; 3], [u64; 3]), Vec3> = HashMap::new();
    let mut crossing = |p: Vec3, q: Vec3| -> Vec3 {
        *crossings.entry(edge_key(p, q)).or_insert_with(|| {
            let (a, b) = ordered(p, q);
            border_point(field, region, a, b)
        })
    };
    let mut result = Vec::with_capacity(triangles.len());
    for triangle in triangles {
        let inside = triangle.map(|p| region(p) < 0.0);
        if inside.iter().all(|&i| i) || !inside.iter().any(|&i| i) {
            result.push(triangle);
            continue;
        }
        // Rotate so the vertex alone on its side comes first.
        let shift = (0..3)
            .find(|&s| {
                let (ia, ib, ic) = (inside[s], inside[(s + 1) % 3], inside[(s + 2) % 3]);
                ib == ic && ia != ib
            })
            .expect("one vertex is alone on its side");
        let (a, b, c) = (
            triangle[shift],
            triangle[(shift + 1) % 3],
            triangle[(shift + 2) % 3],
        );
        let (ab, ac) = (crossing(a, b), crossing(a, c));
        result.extend([[a, ab, ac], [ab, b, c], [ab, c, ac]]);
    }
    result
}

/// An indexed mesh. `colors` is per vertex, only on painted meshes.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub colors: Option<Vec<Color>>,
}

/// Colors the surface: the first region whose field is negative at a
/// triangle's center colors it, else `base`. Shared vertices are merged.
pub fn paint(
    field: &Field,
    triangles: Vec<Triangle>,
    regions: &[(Field, Color)],
    base: Color,
) -> Geometry {
    let mut triangles = refine(field, triangles, regions);
    for (region, _) in regions {
        triangles = cut(field, triangles, region);
    }
    let mut geometry = Geometry {
        colors: Some(Vec::new()),
        ..Geometry::default()
    };
    let colors = geometry.colors.as_mut().expect("just set");
    let mut index_of: HashMap<([u64; 3], [u64; 3]), u32> = HashMap::new();
    for triangle in triangles {
        let center = centroid(triangle);
        let color = regions
            .iter()
            .find(|(region, _)| region(center) < 0.0)
            .map_or(base, |&(_, color)| color);
        for p in triangle {
            let index = *index_of.entry((key(p), key(color))).or_insert_with(|| {
                geometry.positions.push(p);
                geometry.normals.push(normalize(gradient(field, p)));
                colors.push(color);
                u32::try_from(geometry.positions.len() - 1).expect("fewer than 2^32 vertices")
            });
            geometry.indices.push(index);
        }
    }
    geometry
}

/// The first point where a ray from `origin` meets the surface.
pub fn raycast(field: &Field, origin: Vec3, direction: Vec3) -> Vec3 {
    const DISTANCE_MAX: f64 = 2.0;
    const STEPS_MAX: u32 = 256;
    let direction = normalize(direction);
    let mut travelled = 0.0;
    for _ in 0..STEPS_MAX {
        let p = add(origin, scale(direction, travelled));
        let d = field(p);
        if d < 1e-5 {
            return project(field, p);
        }
        travelled += d * 0.8;
        assert!(travelled < DISTANCE_MAX, "the ray missed the surface");
    }
    panic!("the ray did not converge");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_sin_and_cos_match_the_platform() {
        for step in -2000..=2000 {
            let x = f64::from(step) / 100.0;
            assert!((sin(x) - x.sin()).abs() < 1e-14, "sin({x})");
            assert!((cos(x) - x.cos()).abs() < 1e-14, "cos({x})");
        }
    }

    /// Every edge of a closed, consistently wound mesh is used exactly once
    /// in each direction. Painting (refining and cutting) must keep it so,
    /// or the model would have cracks.
    #[test]
    fn painted_meshes_are_watertight() {
        let ball = ellipsoid([0.0; 3], [0.3, 0.2, 0.25]);
        let regions = [
            (
                ellipsoid([0.0, 0.0, 0.25], [0.12, 0.1, 0.1]),
                [1.0, 0.0, 0.0],
            ),
            (plane_below(-0.1), [0.0, 0.0, 1.0]),
        ];
        let surface = mesh(&ball, [-0.4, -0.3, -0.35], [0.4, 0.3, 0.35], 0.05);
        let painted = paint(&ball, surface, &regions, [0.0; 3]);
        let colors = painted.colors.as_ref().expect("painted");
        assert!(colors.contains(&[1.0, 0.0, 0.0]) && colors.contains(&[0.0, 0.0, 1.0]));

        let mut directed: HashMap<([u64; 3], [u64; 3]), i32> = HashMap::new();
        for t in painted.indices.chunks(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (pa, pb) = (painted.positions[a as usize], painted.positions[b as usize]);
                *directed.entry((key(pa), key(pb))).or_default() += 1;
            }
        }
        for (&(a, b), &count) in &directed {
            assert_eq!(count, 1, "edge used more than once");
            assert_eq!(
                directed.get(&(b, a)),
                Some(&1),
                "edge without its twin: a crack"
            );
        }
    }
}
