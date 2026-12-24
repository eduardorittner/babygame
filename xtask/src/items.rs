//! Items: outfits, accessories and vehicles (original designs).
//!
//! Every item is a model whose name is its key in the game's catalog
//! (`babygame_core::gear::ITEMS`). Outfits and accessories are worn: their
//! parts are named after the character part they ride on (`body`, `head`,
//! `arm_left`...), and their geometry is in that part's coordinates, so
//! the game draws each one with the transform of the part under it, and a
//! sleeve swings with its arm. The node's translation is the joint's, only
//! so the file looks right in a glTF viewer.
//!
//! Vehicles stand on the ground at their origin, front toward +Z. Parts
//! named `wheel...` have their origin on the axle (along X), so the game
//! spins them; a plane's `propeller` has its origin on its shaft (along
//! Z), and spins while the plane moves. The empty `seat` node is where her feet go while she rides.
//!
//! Clothes are shells: a body part grown by a few millimeters, cut to
//! where the cloth covers it. They are painted surfaces (with the cartoon
//! outline), like the character.

use std::rc::Rc;

use crate::character::{self, Part};
use crate::sdf::{
    add, cos, cross, dot, ellipsoid, mesh, normalize, paint, raycast, round_cone, scale, sin,
    smooth_union, squash, sub, tilted, union, Color, Field, Geometry, Vec3, PI,
};

/// "painted" carries per-vertex colors and gets the outline; the others are
/// small details drawn in one flat color.
pub const MATERIALS: [(&str, Color); 5] = [
    ("painted", [1.0, 1.0, 1.0]),
    ("chrome", [0.62, 0.62, 0.68]),
    ("stud", [0.98, 0.30, 0.58]),
    ("bead", [0.02, 0.015, 0.03]),
    ("light", [1.0, 0.92, 0.6]),
];

// Linear RGB, as glTF expects (the game converts to sRGB, which lightens).
pub(crate) const PINK: Color = [1.0, 0.42, 0.60];
pub(crate) const PASTEL: Color = [1.0, 0.70, 0.80];
pub(crate) const HOT_PINK: Color = [0.95, 0.10, 0.38];
pub(crate) const WHITE: Color = [1.0, 0.97, 0.95];
/// Blacker than her charcoal fur, so black clothes read on her.
pub(crate) const BLACK: Color = [0.016, 0.014, 0.02];
pub(crate) const CHARCOAL: Color = [0.06, 0.055, 0.065];
pub(crate) const STONE: Color = [0.32, 0.30, 0.27];
pub(crate) const SAGE: Color = [0.25, 0.36, 0.26];
pub(crate) const STRAWBERRY: Color = [0.85, 0.05, 0.16];
pub(crate) const MINT: Color = [0.35, 0.85, 0.65];
pub(crate) const LILAC: Color = [0.62, 0.45, 0.95];
const TIRE: Color = [0.03, 0.03, 0.035];
const HOE_WOOD: Color = [0.62, 0.40, 0.24];

/// How far cloth stands off the fur, in meters.
const CLOTH: f64 = 0.018;
const STEP: f64 = 0.038;
const STEP_FINE: f64 = 0.024;

/// The character's joints, as in `character::parts`.
const BODY: Vec3 = [0.0, 0.0, 0.0];
const HEAD: Vec3 = [0.0, 0.54, 0.0];
const ARM_LEFT: Vec3 = [0.17, 0.48, 0.0];
const ARM_RIGHT: Vec3 = [-0.17, 0.48, 0.0];
const LEG_LEFT: Vec3 = [0.1, 0.2, 0.0];
const LEG_RIGHT: Vec3 = [-0.1, 0.2, 0.0];

pub fn models() -> Vec<(&'static str, Vec<Part>)> {
    vec![
        ("vestido_morango", vestido_morango()),
        ("tutu_bailarina", tutu_bailarina()),
        ("quimono_zen", quimono_zen()),
        ("tunica_lua", tunica_lua()),
        ("jaqueta_rock", jaqueta_rock()),
        ("vestido_gotico", vestido_gotico()),
        ("bolsa_coracao", bolsa_coracao()),
        ("pelucia_coelhinha", pelucia_coelhinha()),
        ("mochila_morcego", mochila_morcego()),
        ("oculos_coracao", oculos_coracao()),
        ("sombrinha_renda", sombrinha_renda()),
        ("enxada", enxada()),
        ("bicicleta", bicicleta()),
        ("patinete", patinete()),
        ("carrinho_rosa", carrinho_rosa()),
        ("aviaozinho_rosa", aviaozinho_rosa()),
        ("biplano_lilas", biplano_lilas()),
        ("jatinho_gotico", jatinho_gotico()),
    ]
}

// ------------------------------------------------------------------ helpers

pub(crate) fn part(
    name: &'static str,
    translation: Vec3,
    pieces: Vec<(&'static str, Geometry)>,
) -> Part {
    Part {
        name,
        translation,
        pieces,
    }
}

pub(crate) fn grown(field: Field, by: f64) -> Field {
    Rc::new(move |p| field(p) - by)
}

/// Inside both.
pub(crate) fn both(a: Field, b: Field) -> Field {
    Rc::new(move |p| a(p).max(b(p)))
}

/// Inside both, with the crease where they meet rounded over about `k`
/// meters: a sharp crease would split the outline into spikes.
pub(crate) fn smooth_both(k: f64, a: Field, b: Field) -> Field {
    Rc::new(move |p| {
        let (da, db) = (a(p), b(p));
        let h = (k - (da - db).abs()).max(0.0) / k;
        da.max(db) + h * h * k * 0.25
    })
}

/// Inside `a` but not `b`.
pub(crate) fn minus(a: Field, b: Field) -> Field {
    Rc::new(move |p| a(p).max(-b(p)))
}

pub(crate) fn above(height: f64) -> Field {
    Rc::new(move |p| height - p[1])
}

pub(crate) fn below(height: f64) -> Field {
    Rc::new(move |p| p[1] - height)
}

/// A ring around the Y axis from `bottom` to `top` that flares: a cone of
/// radius `radius_top` at the top and `radius_bottom` at the bottom, cut
/// flat at both ends. A skirt.
fn skirt(top: f64, bottom: f64, radius_top: f64, radius_bottom: f64) -> Field {
    let cone = round_cone(
        [0.0, top + 0.1, 0.0],
        [0.0, bottom - 0.1, 0.0],
        radius_top * 0.85,
        radius_bottom,
    );
    both(both(cone, below(top)), above(bottom))
}

/// A doughnut around an axis along X: a tire.
pub(crate) fn torus_x(center: Vec3, radius: f64, thickness: f64) -> Field {
    Rc::new(move |p| {
        let (x, y, z) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
        let ring = (y * y + z * z).sqrt() - radius;
        (ring * ring + x * x).sqrt() - thickness
    })
}

/// A rounded box: a capsule squashed into a slab.
/// A box with rounded edges (half its shortest side), `half` its half
/// sizes.
pub(crate) fn slab(center: Vec3, half: Vec3) -> Field {
    let rounding = half[0].min(half[1]).min(half[2]) * 0.5;
    let inner: Vec3 = half.map(|h| h - rounding);
    Rc::new(move |p| {
        let q: Vec3 = std::array::from_fn(|i| (p[i] - center[i]).abs() - inner[i]);
        let o: Vec3 = q.map(|v| v.max(0.0));
        dot(o, o).sqrt() + q[0].max(q[1]).max(q[2]).min(0.0) - rounding
    })
}

/// Polka dots: a lattice of balls `spacing` apart, `radius` wide.
pub(crate) fn dots(spacing: f64, radius: f64, offset: Vec3) -> Field {
    Rc::new(move |p| {
        let mut squared = 0.0;
        for i in 0..3 {
            let q = (p[i] - offset[i]) / spacing;
            let d = (q - q.round_ties_even()) * spacing;
            squared += d * d;
        }
        squared.sqrt() - radius
    })
}

/// Stripes across an axis: bands `width` wide, every `spacing` meters.
pub(crate) fn stripes(axis: usize, spacing: f64, width: f64) -> Field {
    Rc::new(move |p| {
        let q = p[axis] / spacing;
        (q - q.round_ties_even()).abs() * spacing - width / 2.0
    })
}

/// A heart in the XY plane, `size` across, `depth` thick, point down.
pub(crate) fn heart(center: Vec3, size: f64, depth: f64) -> Field {
    let lobe = size * 0.3;
    let shape = smooth_union(
        size * 0.12,
        vec![
            ellipsoid(
                [center[0] - lobe * 0.85, center[1] + lobe * 0.35, center[2]],
                [lobe, lobe, depth],
            ),
            ellipsoid(
                [center[0] + lobe * 0.85, center[1] + lobe * 0.35, center[2]],
                [lobe, lobe, depth],
            ),
            round_cone(
                [center[0], center[1] + lobe * 0.1, center[2]],
                [center[0], center[1] - size * 0.42, center[2]],
                lobe * 1.15,
                size * 0.04,
            ),
        ],
    );
    let half_depth = depth;
    let flat: Field = Rc::new(move |p| (p[2] - center[2]).abs() - half_depth);
    both(shape, flat)
}

/// Meshes `field` inside the box and paints it.
pub(crate) fn painted(
    field: &Field,
    min: Vec3,
    max: Vec3,
    step: f64,
    regions: &[(Field, Color)],
    base: Color,
) -> (&'static str, Geometry) {
    let surface = mesh(field, min, max, step);
    assert!(!surface.is_empty(), "nothing inside the mesh bounds");
    ("painted", paint(field, surface, regions, base))
}

/// A small UV ellipsoid, for details on top (beads, studs, lights).
pub(crate) fn bead(center: Vec3, radii: Vec3) -> Geometry {
    let (rings, segments) = (5, 10);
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
            g.positions.push(add(
                center,
                [n[0] * radii[0], n[1] * radii[1], n[2] * radii[2]],
            ));
            g.normals.push(normalize([
                n[0] / radii[0],
                n[1] / radii[1],
                n[2] / radii[2],
            ]));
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

/// A thin six-sided rod from `a` to `b` that narrows to `radius_b`, for
/// spokes, spikes and poles. Too thin for the outline; open at the ends,
/// which are always inside something or too small to see.
pub(crate) fn rod(a: Vec3, b: Vec3, radius: f64) -> Geometry {
    tapered_rod(a, b, radius, radius)
}

fn tapered_rod(a: Vec3, b: Vec3, radius_a: f64, radius_b: f64) -> Geometry {
    const SIDES: u32 = 6;
    let axis = normalize(sub(b, a));
    let helper = if axis[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let u = normalize(cross(axis, helper));
    let v = cross(axis, u);
    let mut g = Geometry::default();
    for side in 0..=SIDES {
        let angle = 2.0 * PI * f64::from(side) / f64::from(SIDES);
        let normal = add(scale(u, cos(angle)), scale(v, sin(angle)));
        for (end, radius) in [(a, radius_a), (b, radius_b)] {
            g.positions.push(add(end, scale(normal, radius)));
            g.normals.push(normal);
        }
    }
    for side in 0..SIDES {
        let i = side * 2;
        g.indices.extend([i, i + 2, i + 1, i + 1, i + 2, i + 3]);
    }
    g
}

pub(crate) fn merge(geometries: Vec<Geometry>) -> Geometry {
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

// ----------------------------------------------------------- outfit pieces

/// The torso in cloth, from `bottom` up to the neck.
fn top(bottom: f64) -> Field {
    both(
        both(grown(character::body(), CLOTH), above(bottom)),
        below(0.55),
    )
}

/// A sleeve down the arm, ending `above_paw` meters above the paw.
fn sleeve(side: f64, above_paw: f64, widen: f64) -> Field {
    let (arm, paw) = character::arm(side);
    both(grown(arm, CLOTH + widen), above(paw[1] + above_paw))
}

const SLEEVE_BOUNDS: (Vec3, Vec3) = ([-0.25, -0.32, -0.18], [0.25, 0.14, 0.2]);

fn sleeves(
    above_paw: f64,
    widen: f64,
    regions: impl Fn(f64) -> Vec<(Field, Color)>,
    base: Color,
) -> [Part; 2] {
    let (min, max) = SLEEVE_BOUNDS;
    [(1.0, "arm_left", ARM_LEFT), (-1.0, "arm_right", ARM_RIGHT)].map(|(side, name, joint)| {
        let field = sleeve(side, above_paw, widen);
        part(
            name,
            joint,
            vec![painted(&field, min, max, STEP_FINE, &regions(side), base)],
        )
    })
}

/// Trouser legs down to just above the paw.
fn trousers(base: Color) -> [Part; 2] {
    [("leg_left", LEG_LEFT), ("leg_right", LEG_RIGHT)].map(|(name, joint)| {
        let field = both(grown(character::leg(), CLOTH), above(-0.085));
        part(
            name,
            joint,
            vec![painted(
                &field,
                [-0.14, -0.14, -0.14],
                [0.14, 0.12, 0.2],
                STEP_FINE,
                &[],
                base,
            )],
        )
    })
}

const BODY_BOUNDS: (Vec3, Vec3) = ([-0.48, -0.02, -0.46], [0.48, 0.62, 0.46]);

fn body_part(field: &Field, regions: &[(Field, Color)], base: Color) -> Part {
    let (min, max) = BODY_BOUNDS;
    part(
        "body",
        BODY,
        vec![painted(field, min, max, STEP, regions, base)],
    )
}

/// Ruffles: a ring of puffs around the Y axis at `height`.
fn ruffle(height: f64, radius: f64, puff: Vec3, count: u32) -> Field {
    union(
        (0..count)
            .map(|index| {
                let angle = 2.0 * PI * f64::from(index) / f64::from(count);
                ellipsoid(
                    [radius * sin(angle), height, radius * cos(angle) * 0.92],
                    puff,
                )
            })
            .collect(),
    )
}

// ------------------------------------------------------------------ outfits

/// Pink and girly: a strawberry-pink dress with white polka dots, a white
/// collar, and a big strawberry bow on her head.
fn vestido_morango() -> Vec<Part> {
    let dress = smooth_union(0.04, vec![top(0.3), skirt(0.36, 0.11, 0.21, 0.32)]);
    // A rounded white collar: hard cuts would split the outline into spikes.
    let collar = smooth_both(
        0.025,
        grown(character::body(), CLOTH + 0.012),
        smooth_both(0.025, above(0.48), below(0.56)),
    );
    let dress = union(vec![dress, collar.clone()]);
    let regions = [
        (grown(collar, 0.0), WHITE),
        (dots(0.085, 0.022, [0.0, 0.02, 0.0]), WHITE),
    ];
    let [arm_left, arm_right] = sleeves(0.07, 0.02, |_| vec![], PINK);
    vec![
        body_part(&dress, &regions, PINK),
        arm_left,
        arm_right,
        part("head", HEAD, bow(STRAWBERRY, [0.0, 0.62, -0.26], -0.5)),
    ]
}

/// A bow: two loops and a knot, at `center`, tilted back by `tilt`.
fn bow(color: Color, center: Vec3, tilt: f64) -> Vec<(&'static str, Geometry)> {
    let loops = smooth_union(
        0.03,
        vec![
            tilted(
                ellipsoid(add(center, [0.11, 0.02, 0.0]), [0.11, 0.07, 0.04]),
                0.35,
                center,
            ),
            tilted(
                ellipsoid(add(center, [-0.11, 0.02, 0.0]), [0.11, 0.07, 0.04]),
                -0.35,
                center,
            ),
            ellipsoid(center, [0.045, 0.05, 0.05]),
        ],
    );
    let field = rotate_x(loops, tilt, center);
    let knot = ellipsoid(center, [0.05, 0.055, 0.06]);
    vec![painted(
        &field,
        add(center, [-0.3, -0.2, -0.2]),
        add(center, [0.3, 0.2, 0.2]),
        STEP_FINE,
        &[(grown(knot, 0.002), PINK)],
        color,
    )]
}

/// Rotates a shape by `angle` radians around the X axis through `pivot`.
fn rotate_x(field: Field, angle: f64, pivot: Vec3) -> Field {
    let (c, s) = (cos(-angle), sin(-angle));
    Rc::new(move |p| {
        let q = sub(p, pivot);
        field(add([q[0], q[1] * c - q[2] * s, q[1] * s + q[2] * c], pivot))
    })
}

/// Pink and girly: a ballet leotard with a fluffy layered tutu and a
/// little crown of pastel puffs.
fn tutu_bailarina() -> Vec<Part> {
    let tutu = smooth_union(
        0.03,
        vec![
            ellipsoid([0.0, 0.3, 0.0], [0.36, 0.055, 0.34]),
            ruffle(0.3, 0.33, [0.08, 0.06, 0.08], 14),
            ellipsoid([0.0, 0.25, 0.0], [0.3, 0.05, 0.28]),
        ],
    );
    let outfit = union(vec![top(0.22), tutu]);
    let regions = [(
        both(above(0.32), grown(character::body(), CLOTH + 0.01)),
        PASTEL,
    )];
    let (min, max) = BODY_BOUNDS;
    vec![
        part(
            "body",
            BODY,
            vec![painted(&outfit, min, max, STEP_FINE, &regions, PINK)],
        ),
        part("head", HEAD, bow(PASTEL, [0.0, 0.66, -0.2], -0.9)),
    ]
}

/// Dark zen: a long black kimono with wide sleeves, a white collar
/// crossing in front, and a sage obi.
fn quimono_zen() -> Vec<Part> {
    let robe = smooth_union(0.05, vec![top(0.3), skirt(0.34, 0.03, 0.21, 0.27)]);
    let collar: Field = Rc::new(|p: Vec3| {
        // Two bands crossing into a V on the chest.
        if p[2] < 0.05 || p[1] < 0.36 {
            return 1.0;
        }
        let v = (p[1] - 0.36) * 0.55;
        (p[0].abs() - v).abs() - 0.022
    });
    let regions = [(both(above(0.28), below(0.37)), SAGE), (collar, WHITE)];
    let [arm_left, arm_right] = sleeves(0.035, 0.045, |_| vec![], BLACK);
    vec![body_part(&robe, &regions, BLACK), arm_left, arm_right]
}

/// Dark zen: a black tunic with a white enso (the brush circle) on the
/// chest, over charcoal trousers.
fn tunica_lua() -> Vec<Part> {
    let tunic = smooth_union(0.04, vec![top(0.2), skirt(0.3, 0.12, 0.215, 0.25)]);
    // An open circle: a ring with a gap at the top right.
    let enso: Field = Rc::new(|p: Vec3| {
        if p[2] < 0.08 {
            return 1.0;
        }
        let (x, y) = (p[0], p[1] - 0.36);
        let ring = ((x * x + y * y).sqrt() - 0.075).abs() - 0.011;
        let gap = if x > 0.0 && y > 0.0 && y < x * 1.2 {
            0.02
        } else {
            0.0
        };
        ring + gap
    });
    let regions = [(enso, WHITE), (both(above(0.12), below(0.15)), STONE)];
    let [arm_left, arm_right] = sleeves(0.05, 0.01, |_| vec![], BLACK);
    let [leg_left, leg_right] = trousers(CHARCOAL);
    vec![
        body_part(&tunic, &regions, BLACK),
        arm_left,
        arm_right,
        leg_left,
        leg_right,
    ]
}

/// Black and pink metal goth: a black jacket with pink studs on the
/// shoulders, open over a hot pink top, and a pink plaid mini skirt.
fn jaqueta_rock() -> Vec<Part> {
    let jacket = top(0.25);
    let skirt_field = skirt(0.33, 0.17, 0.215, 0.28);
    let outfit = smooth_union(0.02, vec![jacket, skirt_field]);
    let opening: Field = Rc::new(|p: Vec3| {
        if p[2] < 0.05 || p[1] < 0.3 {
            return 1.0;
        }
        p[0].abs() - 0.045 - (p[1] - 0.3) * 0.25
    });
    let plaid: Field = {
        let across = stripes(1, 0.065, 0.02);
        let down = stripes(0, 0.065, 0.02);
        Rc::new(move |p| {
            if p[1] > 0.3 {
                1.0
            } else {
                across(p).min(down(p))
            }
        })
    };
    let regions = [(opening, HOT_PINK), (plaid, BLACK), (below(0.3), PINK)];
    let studs: Vec<Geometry> = (0..7)
        .flat_map(|index| {
            let t = f64::from(index) / 6.0;
            [1.0, -1.0].map(|side| {
                // Along the top of each shoulder.
                let x = side * (0.06 + 0.12 * t);
                let y = 0.565 - 0.12 * t * t;
                let surface = raycast(&character::body(), [x, y + 0.3, -0.02], [0.0, -1.0, 0.0]);
                bead(
                    add(surface, [0.0, CLOTH + 0.008, 0.0]),
                    [0.016, 0.02, 0.016],
                )
            })
        })
        .collect();
    let [arm_left, arm_right] = sleeves(0.04, 0.008, |_| vec![], BLACK);
    let (min, max) = BODY_BOUNDS;
    vec![
        part(
            "body",
            BODY,
            vec![
                painted(&outfit, min, max, STEP_FINE, &regions, BLACK),
                ("stud", merge(studs)),
            ],
        ),
        arm_left,
        arm_right,
    ]
}

/// Black and pink metal goth: a black dress with a hot pink lace-up
/// front, pink ruffles at the hem, and a spiked choker.
fn vestido_gotico() -> Vec<Part> {
    let dress = smooth_union(0.04, vec![top(0.3), skirt(0.36, 0.12, 0.21, 0.31)]);
    let hem = ruffle(0.12, 0.3, [0.07, 0.045, 0.07], 16);
    let choker = both(
        grown(character::body(), CLOTH + 0.015),
        both(above(0.5), below(0.565)),
    );
    let outfit = union(vec![dress, hem.clone(), choker.clone()]);
    // A hot pink panel down the front, crossed by black laces.
    let panel: Field = Rc::new(|p: Vec3| {
        if p[2] < 0.1 {
            return 1.0;
        }
        (p[0].abs() - 0.05).max(0.33 - p[1]).max(p[1] - 0.49)
    });
    let laces = {
        let bands = stripes(1, 0.05, 0.016);
        let panel = panel.clone();
        Rc::new(move |p: Vec3| bands(p).max(panel(p))) as Field
    };
    let regions = [
        (grown(choker, 0.0), BLACK),
        (grown(hem, 0.004), HOT_PINK),
        (laces, BLACK),
        (panel, HOT_PINK),
    ];
    let spikes: Vec<Geometry> = (0..9)
        .map(|index| {
            let angle = PI * (-0.55 + 1.1 * f64::from(index) / 8.0);
            let out = [sin(angle), 0.0, cos(angle)];
            let surface = raycast(
                &character::body(),
                add([0.0, 0.535, 0.0], scale(out, 0.5)),
                scale(out, -1.0),
            );
            let base = add(surface, scale(out, CLOTH + 0.012));
            tapered_rod(base, add(base, scale(out, 0.045)), 0.013, 0.002)
        })
        .collect();
    let (min, max) = BODY_BOUNDS;
    let [arm_left, arm_right] = sleeves(0.075, 0.03, |_| vec![], BLACK);
    vec![
        part(
            "body",
            BODY,
            vec![
                painted(&outfit, min, max, STEP, &regions, BLACK),
                ("chrome", merge(spikes)),
            ],
        ),
        arm_left,
        arm_right,
    ]
}

// -------------------------------------------------------------- accessories

/// A heart-shaped purse hanging from her left paw on a strap.
fn bolsa_coracao() -> Vec<Part> {
    let (_, paw) = character::arm(1.0);
    let center = add(paw, [0.07, -0.13, 0.04]);
    let purse = heart(center, 0.2, 0.035);
    let strap = union(vec![
        round_cone(
            add(paw, [0.0, 0.01, 0.0]),
            add(center, [-0.03, 0.05, 0.0]),
            0.012,
            0.012,
        ),
        round_cone(
            add(paw, [0.0, 0.01, 0.0]),
            add(center, [0.05, 0.05, 0.0]),
            0.012,
            0.012,
        ),
    ]);
    let field = union(vec![purse, strap]);
    let clasp = ellipsoid(add(center, [0.0, 0.02, 0.04]), [0.03, 0.02, 0.03]);
    vec![part(
        "arm_left",
        ARM_LEFT,
        vec![painted(
            &field,
            add(paw, [-0.2, -0.32, -0.15]),
            add(paw, [0.3, 0.1, 0.2]),
            0.012,
            &[(clasp, WHITE), (above(center[1] + 0.06), HOT_PINK)],
            PINK,
        )],
    )]
}

/// A pink bunny plushie hugged in her right arm.
fn pelucia_coelhinha() -> Vec<Part> {
    let (_, paw) = character::arm(-1.0);
    let c = add(paw, [0.03, 0.02, 0.12]);
    let head_center = add(c, [0.0, 0.11, 0.02]);
    let plush = smooth_union(
        0.03,
        vec![
            ellipsoid(c, [0.075, 0.085, 0.065]),
            ellipsoid(head_center, [0.07, 0.062, 0.06]),
            tilted(
                round_cone(
                    add(head_center, [0.03, 0.04, -0.01]),
                    add(head_center, [0.04, 0.16, -0.02]),
                    0.022,
                    0.026,
                ),
                -0.2,
                head_center,
            ),
            tilted(
                round_cone(
                    add(head_center, [-0.03, 0.04, -0.01]),
                    add(head_center, [-0.04, 0.16, -0.02]),
                    0.022,
                    0.026,
                ),
                0.2,
                head_center,
            ),
        ],
    );
    let belly = ellipsoid(add(c, [0.0, -0.01, 0.05]), [0.05, 0.06, 0.04]);
    let eyes = merge(
        [-1.0, 1.0]
            .map(|side| {
                let eye = raycast(
                    &plush,
                    add(head_center, [side * 0.03, 0.005, 0.2]),
                    [0.0, 0.0, -1.0],
                );
                bead(eye, [0.011, 0.013, 0.008])
            })
            .to_vec(),
    );
    vec![part(
        "arm_right",
        ARM_RIGHT,
        vec![
            painted(
                &plush,
                add(c, [-0.15, -0.15, -0.15]),
                add(c, [0.15, 0.36, 0.15]),
                0.014,
                &[(belly, WHITE)],
                PASTEL,
            ),
            ("bead", eyes),
        ],
    )]
}

/// A little black backpack with pink bat wings that peek out above her
/// shoulders.
fn mochila_morcego() -> Vec<Part> {
    let center = [0.0, 0.4, -0.25];
    // Each wing: three scallops fanning up and out from the pack's top.
    let wing = |side: f64| -> Field {
        let root = add(center, [side * 0.1, 0.1, 0.0]);
        smooth_union(
            0.02,
            (0..3)
                .map(|i| {
                    let t = f64::from(i);
                    let tip = add(root, [side * (0.1 + 0.07 * t), 0.16 - 0.06 * t, -0.01]);
                    round_cone(root, tip, 0.03, 0.04)
                })
                .collect(),
        )
    };
    let pack = slab(center, [0.15, 0.16, 0.08]);
    let straps = union(vec![
        round_cone([0.1, 0.56, -0.12], [0.12, 0.25, -0.17], 0.018, 0.018),
        round_cone([-0.1, 0.56, -0.12], [-0.12, 0.25, -0.17], 0.018, 0.018),
    ]);
    let wings = union(vec![wing(1.0), wing(-1.0)]);
    let field = union(vec![smooth_union(0.03, vec![pack.clone(), wings]), straps]);
    let pocket = ellipsoid(add(center, [0.0, -0.05, -0.08]), [0.09, 0.07, 0.035]);
    let (min, max) = BODY_BOUNDS;
    vec![part(
        "body",
        BODY,
        vec![painted(
            &field,
            min,
            [max[0], 0.85, max[2]],
            0.022,
            &[(pocket, HOT_PINK), (grown(pack, 0.006), BLACK)],
            PINK,
        )],
    )]
}

/// Heart-shaped sunglasses.
fn oculos_coracao() -> Vec<Part> {
    let head = character::head();
    let lenses: Vec<(Field, Vec3)> = character::EYES
        .iter()
        .map(|&(x, y)| {
            let surface = raycast(&head, [x, y, 0.8], [0.0, 0.0, -1.0]);
            let center = add(surface, [0.0, -0.01, 0.035]);
            (heart(center, 0.17, 0.012), center)
        })
        .collect();
    let bridge = round_cone(lenses[0].1, lenses[1].1, 0.012, 0.012);
    let temples: Vec<Field> = lenses
        .iter()
        .map(|&(_, c)| {
            let side = c[0].signum();
            round_cone(
                add(c, [side * 0.07, 0.02, -0.02]),
                [side * 0.36, c[1] + 0.03, 0.0],
                0.01,
                0.01,
            )
        })
        .collect();
    let frame = union(
        lenses
            .iter()
            .map(|(lens, _)| grown(lens.clone(), 0.008))
            .chain([bridge])
            .chain(temples)
            .collect(),
    );
    // The frame is the lens grown a little: the part outside the lens
    // itself is the hot pink rim, the inside the dark lens.
    let rim: Field = {
        let lens_l = lenses[0].0.clone();
        let lens_r = lenses[1].0.clone();
        Rc::new(move |p| -(lens_l(p).min(lens_r(p)) + 0.016))
    };
    vec![part(
        "head",
        HEAD,
        vec![painted(
            &frame,
            [-0.45, 0.1, -0.1],
            [0.45, 0.55, 0.5],
            0.01,
            &[(rim, HOT_PINK)],
            [0.12, 0.01, 0.06],
        )],
    )]
}

/// A pink parasol with a white lace edge, held over her shoulder.
fn sombrinha_renda() -> Vec<Part> {
    let (_, paw) = character::arm(-1.0);
    let grip = add(paw, [0.0, 0.0, 0.04]);
    let tip = add(grip, [-0.22, 1.05, -0.08]);
    let axis = normalize(sub(tip, grip));
    let center = add(tip, scale(axis, -0.12));
    // The pole's frame: `along` up the pole, the other two across it.
    let across = normalize(cross(axis, [0.0, 0.0, 1.0]));
    let other = cross(across, axis);
    let local = move |p: Vec3| {
        let q = sub(p, center);
        [dot(q, across), dot(q, axis), dot(q, other)]
    };
    // A shallow dome, cut flat underneath, with a scalloped lace edge.
    let dome = ellipsoid([0.0, -0.06, 0.0], [0.46, 0.2, 0.46]);
    let scallops = ruffle(-0.1, 0.44, [0.06, 0.035, 0.06], 14);
    let edge = scallops.clone();
    let canopy: Field = Rc::new(move |p| {
        let q = local(p);
        dome(q).max(-0.09 - q[1]).min(scallops(q))
    });
    let lace: Field = Rc::new(move |p| edge(local(p)) - 0.004);
    let handle = round_cone(
        add(grip, scale(axis, -0.06)),
        add(grip, scale(axis, 0.03)),
        0.026,
        0.02,
    );
    let field = union(vec![canopy, handle]);
    vec![part(
        "arm_right",
        ARM_RIGHT,
        vec![
            painted(
                &field,
                [-1.05, -0.4, -0.65],
                [0.3, 1.25, 0.55],
                0.03,
                &[(lace, WHITE)],
                PINK,
            ),
            ("chrome", rod(add(grip, scale(axis, 0.02)), tip, 0.011)),
        ],
    )]
}

/// A little garden hoe, held in her right paw like a walking stick: a
/// wooden handle with a pink grip, and a flat blade by the ground.
fn enxada() -> Vec<Part> {
    let (_, paw) = character::arm(-1.0);
    let grip = add(paw, [0.0, 0.0, 0.03]);
    let top = add(grip, [0.02, 0.24, -0.1]);
    let bottom = add(grip, [-0.04, -0.25, 0.2]);
    let blade_center = add(bottom, [0.0, -0.01, 0.07]);
    let handle = round_cone(top, bottom, 0.02, 0.018);
    let blade = slab(blade_center, [0.1, 0.016, 0.07]);
    let field = union(vec![handle, blade.clone()]);
    let band = ellipsoid(grip, [0.06, 0.07, 0.06]);
    vec![part(
        "arm_right",
        ARM_RIGHT,
        vec![painted(
            &field,
            add(paw, [-0.2, -0.36, -0.2]),
            add(paw, [0.2, 0.34, 0.4]),
            0.012,
            &[(grown(blade, 0.004), STONE), (band, PINK)],
            HOE_WOOD,
        )],
    )]
}

// ----------------------------------------------------------------- vehicles

fn wheel_part(
    name: &'static str,
    axle: Vec3,
    radius: f64,
    thickness: f64,
    hub: Color,
    spokes: u32,
) -> Part {
    let tire = torus_x([0.0; 3], radius, thickness);
    let hub_field = squash(
        ellipsoid([0.0; 3], [1.0, 1.0, 1.0]),
        [thickness * 1.3, radius * 0.25, radius * 0.25],
    );
    let field = union(vec![tire, hub_field.clone()]);
    let extent = radius + thickness * 2.0;
    let mut pieces = vec![painted(
        &field,
        [-thickness * 2.5, -extent, -extent],
        [thickness * 2.5, extent, extent],
        (thickness * 0.8).min(0.026),
        &[(grown(hub_field, 0.002), hub)],
        TIRE,
    )];
    if spokes > 0 {
        let rods = (0..spokes)
            .map(|index| {
                let angle = 2.0 * PI * f64::from(index) / f64::from(spokes);
                let rim = [0.0, radius * cos(angle), radius * sin(angle)];
                rod([0.0; 3], rim, 0.006)
            })
            .collect();
        pieces.push(("chrome", merge(rods)));
    }
    part(name, axle, pieces)
}

/// A pink bicycle with a white seat and a basket of flowers in front,
/// small enough for her short legs.
fn bicicleta() -> Vec<Part> {
    const R: f64 = 0.22;
    let back = [0.0, R, -0.38];
    let front = [0.0, R, 0.38];
    let crank = [0.0, 0.24, -0.02];
    let seat_post = [0.0, 0.5, -0.2];
    let head_tube = [0.0, 0.6, 0.25];
    let bar = [0.0, 0.74, 0.3];
    let seat = ellipsoid([0.0, 0.52, -0.22], [0.09, 0.03, 0.11]);
    let tube = |a: Vec3, b: Vec3| round_cone(a, b, 0.022, 0.022);
    let frame = union(vec![
        tube(back, crank),
        tube(back, seat_post),
        tube(crank, seat_post),
        tube(crank, head_tube),
        tube(seat_post, head_tube),
        tube(head_tube, front),
        tube(head_tube, bar),
        round_cone([0.18, 0.75, 0.29], [-0.18, 0.75, 0.29], 0.02, 0.02),
        seat.clone(),
        // Pedals.
        slab([0.1, 0.24, -0.02], [0.035, 0.014, 0.045]),
        slab([-0.1, 0.24, -0.02], [0.035, 0.014, 0.045]),
    ]);
    let basket_center = [0.0, 0.62, 0.45];
    let basket_half = [0.13, 0.075, 0.09];
    let basket = minus(
        slab(basket_center, basket_half),
        slab(add(basket_center, [0.0, 0.04, 0.0]), [0.11, 0.075, 0.07]),
    );
    let flowers = union(
        [(-0.06, 0.02), (0.0, -0.03), (0.06, 0.02)]
            .iter()
            .map(|&(x, z)| ellipsoid(add(basket_center, [x, 0.07, z]), [0.04, 0.03, 0.04]))
            .collect(),
    );
    let field = union(vec![frame, basket, flowers.clone()]);
    let basket_box: Field = Rc::new(move |p: Vec3| {
        let q = sub(p, basket_center);
        (q[0].abs() - basket_half[0] - 0.01)
            .max(q[1].abs() - basket_half[1] - 0.01)
            .max(q[2].abs() - basket_half[2] - 0.01)
    });
    let grips: Field = Rc::new(|p: Vec3| (0.12 - p[0].abs()).max(0.7 - p[1]));
    let regions = [
        (grown(flowers, 0.003), HOT_PINK),
        (grown(seat, 0.004), WHITE),
        (grips, WHITE),
        (basket_box, [0.85, 0.62, 0.36]),
    ];
    vec![
        part(
            "frame",
            [0.0; 3],
            vec![painted(
                &field,
                [-0.3, 0.1, -0.5],
                [0.3, 0.85, 0.62],
                0.016,
                &regions,
                PINK,
            )],
        ),
        wheel_part("wheel_back", back, R, 0.025, WHITE, 10),
        wheel_part("wheel_front", front, R, 0.025, WHITE, 10),
        // Her body's lowest point is 0.09 above her feet: on the saddle.
        part("seat", [0.0, 0.46, -0.21], vec![]),
    ]
}

/// A lilac kick scooter with mint grips and a pink heart on the stem.
fn patinete() -> Vec<Part> {
    const R: f64 = 0.085;
    let back = [0.0, R, -0.36];
    let front = [0.0, R, 0.36];
    let deck = slab([0.0, 0.11, -0.02], [0.09, 0.025, 0.36]);
    let stem = round_cone([0.0, 0.12, 0.36], [0.0, 0.74, 0.3], 0.026, 0.022);
    let fork = round_cone([0.0, 0.1, 0.38], front, 0.02, 0.02);
    let bar = round_cone([0.2, 0.74, 0.3], [-0.2, 0.74, 0.3], 0.022, 0.022);
    let badge = heart([0.0, 0.48, 0.355], 0.12, 0.02);
    let fender = both(
        torus_x(back, R + 0.025, 0.014),
        Rc::new(move |p: Vec3| back[2] - 0.02 - p[2] + (R * 0.3 - (p[1] - back[1])).max(0.0))
            as Field,
    );
    let field = union(vec![deck, stem, fork, bar, badge.clone(), fender]);
    // The ends of the handlebar, past 12 cm from the middle.
    let grips: Field = Rc::new(|p: Vec3| p[0].abs() - 0.12);
    let tape = both(above(0.135), Rc::new(|p: Vec3| p[0].abs() - 0.07) as Field);
    vec![
        part(
            "frame",
            [0.0; 3],
            vec![painted(
                &field,
                [-0.3, 0.0, -0.5],
                [0.3, 0.85, 0.55],
                0.014,
                &[
                    (grown(badge, 0.002), HOT_PINK),
                    (both(above(0.7), grips), MINT),
                    (tape, CHARCOAL),
                ],
                LILAC,
            )],
        ),
        wheel_part("wheel_back", back, R, 0.028, PINK, 0),
        wheel_part("wheel_front", front, R, 0.028, PINK, 0),
        part("seat", [0.0, 0.135, -0.04], vec![]),
    ]
}

/// A small, round, pink convertible with hearts on the doors.
fn carrinho_rosa() -> Vec<Part> {
    const R: f64 = 0.17;
    let hull = smooth_union(
        0.1,
        vec![
            ellipsoid([0.0, 0.38, 0.0], [0.5, 0.25, 0.9]),
            ellipsoid([0.0, 0.42, 0.45], [0.45, 0.2, 0.45]),
        ],
    );
    let wheel_wells = union(
        [(0.42, 0.5), (-0.42, 0.5), (0.42, -0.5), (-0.42, -0.5)]
            .iter()
            .map(|&(x, z)| ellipsoid([x, R, z], [0.14, R + 0.04, R + 0.04]))
            .collect(),
    );
    let cockpit = ellipsoid([0.0, 0.7, -0.18], [0.36, 0.3, 0.42]);
    let not_cockpit: Field = Rc::new(move |p| -cockpit(p));
    let not_wells: Field = Rc::new(move |p| -wheel_wells(p));
    let body = smooth_both(
        0.05,
        smooth_both(0.08, smooth_both(0.06, hull, below(0.6)), not_cockpit),
        not_wells,
    );
    let windshield = both(
        rotate_x(
            slab([0.0, 0.72, 0.3], [0.33, 0.12, 0.022]),
            -0.5,
            [0.0, 0.62, 0.3],
        ),
        above(0.56),
    );
    let wheel = ellipsoid([0.0, 0.6, 0.14], [0.07, 0.07, 0.03]);
    let column = round_cone([0.0, 0.6, 0.14], [0.0, 0.5, 0.3], 0.018, 0.02);
    let bumpers = union(vec![
        round_cone([0.32, 0.26, 0.86], [-0.32, 0.26, 0.86], 0.04, 0.04),
        round_cone([0.32, 0.26, -0.86], [-0.32, 0.26, -0.86], 0.04, 0.04),
    ]);
    let heart_side = |side: f64| -> Field {
        let h = heart([0.0, 0.42, -0.05], 0.2, 0.5);
        Rc::new(move |p: Vec3| if p[0] * side > 0.3 { h(p) } else { 1.0 })
    };
    let field = union(vec![
        body,
        bumpers.clone(),
        wheel.clone(),
        column,
        windshield.clone(),
    ]);
    let regions = [
        (grown(windshield, 0.003), [0.55, 0.80, 0.95]),
        (heart_side(1.0), WHITE),
        (heart_side(-1.0), WHITE),
        (grown(bumpers, 0.002), WHITE),
        (grown(wheel, 0.002), CHARCOAL),
        (
            grown(ellipsoid([0.0, 0.7, -0.18], [0.36, 0.3, 0.42]), 0.03),
            PASTEL,
        ),
    ];
    let lights = merge(
        [0.28, -0.28]
            .iter()
            .map(|&x| bead([x, 0.42, 0.86], [0.06, 0.05, 0.03]))
            .collect(),
    );
    vec![
        part(
            "body",
            [0.0; 3],
            vec![
                painted(
                    &field,
                    [-0.6, 0.0, -1.0],
                    [0.6, 0.95, 1.0],
                    0.036,
                    &regions,
                    PINK,
                ),
                ("light", lights),
            ],
        ),
        wheel_part(
            "wheel_back_left",
            [0.42, R, -0.5],
            R - 0.035,
            0.05,
            WHITE,
            0,
        ),
        wheel_part(
            "wheel_back_right",
            [-0.42, R, -0.5],
            R - 0.035,
            0.05,
            WHITE,
            0,
        ),
        wheel_part(
            "wheel_front_left",
            [0.42, R, 0.5],
            R - 0.035,
            0.05,
            WHITE,
            0,
        ),
        wheel_part(
            "wheel_front_right",
            [-0.42, R, 0.5],
            R - 0.035,
            0.05,
            WHITE,
            0,
        ),
        part("seat", [0.0, 0.2, -0.2], vec![]),
    ]
}

// ------------------------------------------------------------------- planes

/// What sets one plane apart from another.
struct PlaneLook {
    body: Color,
    wings: Color,
    accent: Color,
    /// A second wing above, on struts.
    biplane: bool,
    /// Swept wings and a glowing engine instead of a propeller.
    jet: bool,
}

/// A small, round, cartoon plane, about 2.4 m long and 2.8 m across the
/// wings, with an open cockpit, three little wheels and hearts on the tail.
fn plane(look: PlaneLook) -> Vec<Part> {
    const R: f64 = 0.13;
    let fuselage = smooth_union(
        0.18,
        vec![
            ellipsoid([0.0, 0.62, 0.15], [0.36, 0.36, 0.95]),
            round_cone([0.0, 0.66, -0.5], [0.0, 0.8, -1.2], 0.26, 0.07),
        ],
    );
    let cockpit = ellipsoid([0.0, 0.98, -0.05], [0.25, 0.3, 0.36]);
    let not_cockpit: Field = Rc::new(move |p| -cockpit(p));
    let body = smooth_both(0.05, fuselage, not_cockpit);
    let wing = if look.jet {
        // Swept back: thick at the root, thin and back at the tips.
        let sweep: Field = {
            let w = ellipsoid([0.0, 0.5, 0.0], [1.25, 0.06, 0.4]);
            Rc::new(move |p: Vec3| w([p[0], p[1], p[2] + p[0].abs() * 0.45]))
        };
        sweep
    } else {
        ellipsoid([0.0, 0.5, 0.2], [1.4, 0.06, 0.3])
    };
    let mut wings = vec![wing];
    let mut struts = Vec::new();
    if look.biplane {
        wings.push(ellipsoid([0.0, 1.25, 0.25], [1.35, 0.055, 0.28]));
        for x in [-0.9, 0.9] {
            struts.push(round_cone([x, 0.5, 0.2], [x, 1.25, 0.25], 0.025, 0.025));
        }
        struts.push(round_cone(
            [0.25, 0.85, 0.3],
            [0.2, 1.25, 0.25],
            0.025,
            0.025,
        ));
        struts.push(round_cone(
            [-0.25, 0.85, 0.3],
            [-0.2, 1.25, 0.25],
            0.025,
            0.025,
        ));
    }
    let wings = union(wings);
    let fin = ellipsoid([0.0, 1.05, -1.05], [0.035, 0.3, 0.2]);
    let stabilizer = ellipsoid([0.0, 0.8, -1.1], [0.55, 0.035, 0.15]);
    let gear_legs = union(vec![
        round_cone([0.35, 0.5, 0.35], [0.35, R, 0.35], 0.03, 0.025),
        round_cone([-0.35, 0.5, 0.35], [-0.35, R, 0.35], 0.03, 0.025),
        round_cone([0.0, 0.6, -0.9], [0.0, 0.08, -0.95], 0.025, 0.02),
    ]);
    let nose = if look.jet {
        ellipsoid([0.0, 0.62, 1.05], [0.2, 0.2, 0.18])
    } else {
        ellipsoid([0.0, 0.62, 1.08], [0.13, 0.13, 0.14])
    };
    let tail_heart: Field = {
        let h = heart([-1.05, 1.03, 0.0], 0.22, 0.06);
        // Drawn in the YZ plane: swap X and Z.
        Rc::new(move |p: Vec3| h([p[2], p[1], p[0]]))
    };
    let mut shapes = vec![
        body,
        wings.clone(),
        fin.clone(),
        stabilizer,
        gear_legs.clone(),
        nose.clone(),
    ];
    shapes.extend(struts);
    let field = union(shapes);
    let rim: Field = {
        let c = ellipsoid([0.0, 0.98, -0.05], [0.25, 0.3, 0.36]);
        grown(c, 0.04)
    };
    let regions = [
        (grown(tail_heart, 0.004), look.accent),
        (grown(nose.clone(), 0.003), look.accent),
        (grown(gear_legs, 0.003), CHARCOAL),
        (rim, look.accent),
        (grown(wings, 0.003), look.wings),
        (grown(fin, 0.003), look.wings),
    ];
    let mut body_pieces = vec![painted(
        &field,
        [-1.5, 0.0, -1.35],
        [1.5, 1.4, 1.3],
        0.036,
        &regions,
        look.body,
    )];
    if look.jet {
        // The engine's glow, at the back.
        body_pieces.push(("light", bead([0.0, 0.79, -1.24], [0.06, 0.06, 0.03])));
    }
    let mut parts = vec![
        part("body", [0.0; 3], body_pieces),
        wheel_part("wheel_left", [0.35, R, 0.35], R - 0.03, 0.045, WHITE, 0),
        wheel_part("wheel_right", [-0.35, R, 0.35], R - 0.03, 0.045, WHITE, 0),
        wheel_part("wheel_back", [0.0, 0.07, -0.95], 0.05, 0.025, WHITE, 0),
        // In the cockpit, sitting low.
        part("seat", [0.0, 0.52, -0.05], vec![]),
    ];
    if !look.jet {
        let blades = union(vec![
            ellipsoid([0.0, 0.0, 0.0], [0.06, 0.42, 0.025]),
            ellipsoid([0.0, 0.0, -0.06], [0.07, 0.07, 0.07]),
        ]);
        parts.push(part(
            "propeller",
            [0.0, 0.62, 1.2],
            vec![painted(
                &blades,
                [-0.15, -0.5, -0.15],
                [0.15, 0.5, 0.08],
                0.02,
                &[],
                WHITE,
            )],
        ));
    }
    parts
}

/// A round pink propeller plane with white wings.
fn aviaozinho_rosa() -> Vec<Part> {
    plane(PlaneLook {
        body: PINK,
        wings: WHITE,
        accent: HOT_PINK,
        biplane: false,
        jet: false,
    })
}

/// A lilac biplane with mint wings.
fn biplano_lilas() -> Vec<Part> {
    plane(PlaneLook {
        body: LILAC,
        wings: MINT,
        accent: PINK,
        biplane: true,
        jet: false,
    })
}

/// A black jet with swept hot-pink wings.
fn jatinho_gotico() -> Vec<Part> {
    plane(PlaneLook {
        body: CHARCOAL,
        wings: HOT_PINK,
        accent: HOT_PINK,
        biplane: false,
        jet: true,
    })
}
