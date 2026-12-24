//! The village's models (original designs): the five houses, the room the
//! game shows inside them, furniture, pets and pet accessories.
//!
//! Each model's name is its key: the house keys of
//! `babygame_core::village::HouseId::key`, "sala" for the room (with
//! "guarda_roupa", her wardrobe, and "mesa_projetos", the table where she
//! plans her decorating, which are always in her house), and item
//! keys from `babygame_core::gear::ITEMS` for the rest. Everything stands
//! on the ground at its origin with its front toward +Z; a house's front
//! is the side with the door. Pet accessories are in the pets'
//! coordinates: all three pets share the same body, neck and head spots,
//! so one collar fits them all.
//!
//! The houses are built of flat faces (`blocks.rs`) so their walls, roofs
//! and frames keep sharp edges; the rest are sampled smooth surfaces, simple
//! placeholders in the game's style.

use std::rc::Rc;

use crate::blocks::{Blocks, Rect, Wall};
use crate::character::Part;
use crate::items::{
    above, bead, below, both, dots, grown, heart, minus, painted, part, slab, smooth_both, stripes,
    HOT_PINK, LILAC, MINT, PASTEL, PINK, STONE, WHITE,
};
use crate::sdf::{add, ellipsoid, round_cone, smooth_union, union, Color, Field, Geometry, Vec3};

pub use crate::items::MATERIALS;

const SKY_BLUE: Color = [0.55, 0.75, 1.0];
const GLASS: Color = [0.70, 0.88, 1.0];
const WOOD: Color = [0.62, 0.40, 0.24];
const WOOD_LIGHT: Color = [0.88, 0.70, 0.50];
const TERRACOTTA: Color = [0.80, 0.38, 0.22];
const LEAF: Color = [0.30, 0.70, 0.35];
const LEMON: Color = [1.0, 0.88, 0.35];
const CREAM: Color = [1.0, 0.94, 0.84];
const GREY_CAT: Color = [0.55, 0.55, 0.62];
const BEIGE: Color = [0.86, 0.66, 0.42];

pub fn models() -> Vec<(&'static str, Vec<Part>)> {
    vec![
        (
            "casa",
            house(look(PASTEL, PINK, WHITE, WHITE, HOT_PINK), Sign::Heart),
        ),
        (
            "boutique",
            house(look(WHITE, LILAC, HOT_PINK, LILAC, HOT_PINK), Sign::Bow),
        ),
        (
            "garagem",
            house(look(MINT, STONE, LEMON, WHITE, LEMON), Sign::Wheel),
        ),
        (
            "pet_shop",
            house(look(LEMON, WOOD, PINK, WHITE, PINK), Sign::Paw),
        ),
        (
            "acessorios",
            house(look(CREAM, LILAC, HOT_PINK, WHITE, LILAC), Sign::Ring),
        ),
        (
            "hangar",
            house(look(SKY_BLUE, WHITE, PINK, WHITE, WHITE), Sign::Wings),
        ),
        ("sala", sala()),
        ("guarda_roupa", guarda_roupa()),
        ("mesa_projetos", mesa_projetos()),
        ("cama_nuvem", cama_nuvem()),
        ("sofa_coracao", sofa_coracao()),
        ("mesinha_cha", mesinha_cha()),
        ("luminaria_lua", luminaria_lua()),
        ("plantinha", plantinha()),
        ("tapete_redondo", tapete_redondo()),
        ("estante_livros", estante_livros()),
        ("penteadeira", penteadeira()),
        ("gatinho", pet(GREY_CAT, Ears::Pointy, WHITE)),
        ("cachorrinho", pet(BEIGE, Ears::Floppy, WOOD)),
        ("coelhinho", pet(WHITE, Ears::Long, PINK)),
        ("coleira_coracao", coleira_coracao()),
        ("lacinho_pet", lacinho_pet()),
        ("capinha_pet", capinha_pet()),
        ("chapeuzinho_pet", chapeuzinho_pet()),
    ]
}

/// One painted part at the origin.
fn solid(
    field: &Field,
    min: Vec3,
    max: Vec3,
    step: f64,
    regions: &[(Field, Color)],
    base: Color,
) -> Vec<Part> {
    vec![part(
        "body",
        [0.0; 3],
        vec![painted(field, min, max, step, regions, base)],
    )]
}

/// A ring in the XZ plane (around the Y axis).
fn ring_y(center: Vec3, radius: f64, thickness: f64) -> Field {
    Rc::new(move |p| {
        let (x, y, z) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
        let r = (x * x + z * z).sqrt() - radius;
        (r * r + y * y).sqrt() - thickness
    })
}

/// A ring in the XY plane (facing +Z).
fn ring_z(center: Vec3, radius: f64, thickness: f64) -> Field {
    Rc::new(move |p| {
        let (x, y, z) = (p[0] - center[0], p[1] - center[1], p[2] - center[2]);
        let r = (x * x + y * y).sqrt() - radius;
        (r * r + z * z).sqrt() - thickness
    })
}

/// What hangs over a shop's door, so each house reads from afar.
#[derive(Clone, Copy)]
enum Sign {
    Heart,
    Bow,
    Wheel,
    Paw,
    /// A ring with a gem: the accessory shop.
    Ring,
    /// A little plane: the hangar.
    Wings,
}

/// A house's colors; the sign is in the trim's color, or pink on a
/// white trim.
fn look(wall: Color, roof: Color, trim: Color, frame: Color, door: Color) -> Look {
    let sign = if trim == WHITE { HOT_PINK } else { trim };
    Look {
        wall,
        roof,
        trim,
        frame,
        door,
        sign,
    }
}

/// A house's colors.
#[derive(Clone, Copy)]
struct Look {
    wall: Color,
    roof: Color,
    /// Corner boards, the band under the eaves, the roof's edges.
    trim: Color,
    /// Around the door and the windows.
    frame: Color,
    door: Color,
    sign: Color,
}

/// Half the walls' width (along X) and depth (along Z).
const HOUSE_HALF_WIDTH: f64 = 2.1;
const HOUSE_HALF_DEPTH: f64 = 1.9;
/// The stone base: its top, and how far it sinks below the origin. The
/// planet is 38 m round, so a house's corners stand about 13 cm above the
/// ground under its center; the base reaches down past that.
const PLINTH_TOP: f64 = 0.3;
const PLINTH_BOTTOM: f64 = -0.45;
const PLINTH_LEDGE: f64 = 0.07;
const WALL_TOP: f64 = 2.5;
/// The roof's underside at the ridge: it rests on the gables.
const RIDGE: f64 = 4.2;
const ROOF_THICKNESS: f64 = 0.18;
const EAVE_OVERHANG: f64 = 0.4;
const GABLE_OVERHANG: f64 = 0.3;
const PLINTH: Color = [0.55, 0.48, 0.52];
const PLINTH_LIGHT: Color = [0.72, 0.66, 0.69];

fn shade(color: Color, factor: f64) -> Color {
    color.map(|c| c * factor)
}

/// A house about 4.2 m wide (the game's walls are a 3 m circle): straight
/// walls on a stone base, a gabled roof resting on them, a recessed door
/// and windows with frames and sills, and a sign on the front gable.
fn house(look: Look, sign: Sign) -> Vec<Part> {
    let (w, d) = (HOUSE_HALF_WIDTH, HOUSE_HALF_DEPTH);
    let wide_door = matches!(sign, Sign::Wheel | Sign::Wings);
    let mut b = Blocks::new();

    b.cuboid(
        [-w - PLINTH_LEDGE, PLINTH_BOTTOM, -d - PLINTH_LEDGE],
        [w + PLINTH_LEDGE, PLINTH_TOP, d + PLINTH_LEDGE],
        PLINTH,
    );

    let height = WALL_TOP - PLINTH_TOP;
    let walls = [
        Wall {
            origin: [-w, PLINTH_TOP, d],
            along: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            width: 2.0 * w,
            height,
        },
        Wall {
            origin: [w, PLINTH_TOP, d],
            along: [0.0, 0.0, -1.0],
            up: [0.0, 1.0, 0.0],
            width: 2.0 * d,
            height,
        },
        Wall {
            origin: [w, PLINTH_TOP, -d],
            along: [-1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            width: 2.0 * w,
            height,
        },
        Wall {
            origin: [-w, PLINTH_TOP, -d],
            along: [0.0, 0.0, 1.0],
            up: [0.0, 1.0, 0.0],
            width: 2.0 * d,
            height,
        },
    ];
    let reveal = shade(look.wall, 0.82);
    for (index, wall) in walls.iter().enumerate() {
        let middle = wall.width * 0.5;
        let window = |center: f64| Rect {
            left: center - 0.36,
            right: center + 0.36,
            bottom: 0.75,
            top: 1.6,
        };
        let mut windows = Vec::new();
        let mut door = None;
        if index == 0 {
            let half = if wide_door { 1.25 } else { 0.5 };
            door = Some(Rect {
                left: middle - half,
                right: middle + half,
                bottom: 0.0,
                top: if wide_door { 1.85 } else { 1.7 },
            });
            if !wide_door {
                windows = vec![window(middle - 1.3), window(middle + 1.3)];
            }
        } else {
            windows = vec![window(middle)];
        }
        let mut openings: Vec<(Rect, Color)> = windows.iter().map(|&r| (r, GLASS)).collect();
        openings.extend(door.map(|r| (r, look.door)));
        b.wall_with_openings(wall, &openings, 0.14, look.wall, reveal);
        for &r in &windows {
            window_frame(&mut b, wall, r, look, index == 0);
        }
        if let Some(r) = door {
            door_frame(&mut b, wall, r, look, wide_door);
        }
    }

    // Corner boards, and the band under the eaves.
    for (x, z) in [(w, d), (-w, d), (w, -d), (-w, -d)] {
        let (sx, sz) = (x.signum(), z.signum());
        let (x0, x1) = (x - sx * 0.12, x + sx * 0.04);
        let (z0, z1) = (z - sz * 0.12, z + sz * 0.04);
        b.cuboid(
            [x0.min(x1), PLINTH_TOP, z0.min(z1)],
            [x0.max(x1), WALL_TOP, z0.max(z1)],
            look.trim,
        );
    }
    b.cuboid(
        [-w - 0.03, WALL_TOP - 0.16, -d - 0.03],
        [w + 0.03, WALL_TOP, d + 0.03],
        look.trim,
    );

    // The gables, exactly under the roof.
    for z in [d, -d] {
        b.polygon(
            &[[-w, WALL_TOP, z], [w, WALL_TOP, z], [0.0, RIDGE, z]],
            [0.0, 0.0, z.signum()],
            look.wall,
        );
    }

    // The roof: two panels whose undersides lie on the gables' slopes.
    let slope = (RIDGE - WALL_TOP) / w;
    let eave_x = w + EAVE_OVERHANG;
    let eave_y = RIDGE - slope * eave_x;
    let end_z = d + GABLE_OVERHANG;
    let lift = [0.0, ROOF_THICKNESS * (1.0 + slope * slope).sqrt(), 0.0];
    for side in [1.0, -1.0] {
        b.raised(
            [
                [0.0, RIDGE, -end_z],
                [0.0, RIDGE, end_z],
                [side * eave_x, eave_y, end_z],
                [side * eave_x, eave_y, -end_z],
            ],
            lift,
            look.roof,
            shade(look.roof, 0.7),
            look.trim,
        );
    }
    let ridge_top = RIDGE + lift[1];
    // Rows of shingles: a thin lip across each panel every so often.
    let courses = 5;
    for side in [1.0, -1.0] {
        for k in 1..=courses {
            let x = eave_x * f64::from(k) / f64::from(courses) - 0.02;
            let y = RIDGE - slope * x + lift[1];
            let (x0, x1) = (x - 0.09, x);
            let y0 = y + slope * 0.09;
            b.raised(
                [
                    [side * x0, y0, -end_z],
                    [side * x0, y0, end_z],
                    [side * x1, y, end_z],
                    [side * x1, y, -end_z],
                ],
                [0.0, 0.035, 0.0],
                shade(look.roof, 0.88),
                look.roof,
                shade(look.roof, 0.75),
            );
        }
    }
    b.cuboid(
        [-0.12, ridge_top - 0.1, -end_z - 0.03],
        [0.12, ridge_top + 0.07, end_z + 0.03],
        look.trim,
    );
    if matches!(sign, Sign::Heart) {
        // Her house has a chimney.
        let (x0, x1, z0, z1) = (0.75, 1.2, -1.05, -0.6);
        let foot = RIDGE - slope * x1;
        b.cuboid([x0, foot, z0], [x1, ridge_top + 0.35, z1], WHITE);
        b.cuboid(
            [x0 - 0.06, ridge_top + 0.35, z0 - 0.06],
            [x1 + 0.06, ridge_top + 0.47, z1 + 0.06],
            look.roof,
        );
    }

    // A step up to the door.
    let step_half = if wide_door { 1.45 } else { 0.75 };
    b.cuboid(
        [-step_half, PLINTH_BOTTOM, d + PLINTH_LEDGE],
        [step_half, PLINTH_TOP - 0.14, d + 0.55],
        PLINTH_LIGHT,
    );

    let at = [0.0, WALL_TOP + 0.62, d + 0.14];
    let sign_field = sign_shape(sign, at);
    let sign_piece = painted(
        &sign_field,
        add(at, [-0.75, -0.65, -0.3]),
        add(at, [0.75, 0.65, 0.3]),
        0.03,
        &[],
        look.sign,
    );
    vec![part(
        "body",
        [0.0; 3],
        vec![("painted", b.finish()), sign_piece],
    )]
}

/// A window's frame on the wall, the cross in its glass, a sill, and on
/// the front a flower box under it.
fn window_frame(b: &mut Blocks, wall: &Wall, r: Rect, look: Look, flowers: bool) {
    let f = 0.07;
    let depth = 0.14;
    let frame = |b: &mut Blocks, rect: Rect, out: f64| b.on_wall(wall, rect, 0.0, out, look.frame);
    frame(
        b,
        Rect {
            left: r.left - f,
            right: r.left,
            ..r
        },
        0.04,
    );
    frame(
        b,
        Rect {
            left: r.right,
            right: r.right + f,
            ..r
        },
        0.04,
    );
    frame(
        b,
        Rect {
            left: r.left - f - 0.03,
            right: r.right + f + 0.03,
            bottom: r.top,
            top: r.top + f + 0.02,
        },
        0.06,
    );
    let (cu, cv) = ((r.left + r.right) * 0.5, (r.bottom + r.top) * 0.5);
    let bar = 0.025;
    b.on_wall(
        wall,
        Rect {
            left: cu - bar,
            right: cu + bar,
            ..r
        },
        -depth,
        -depth + 0.03,
        look.frame,
    );
    b.on_wall(
        wall,
        Rect {
            bottom: cv - bar,
            top: cv + bar,
            ..r
        },
        -depth,
        -depth + 0.03,
        look.frame,
    );
    let sill = Rect {
        left: r.left - f - 0.06,
        right: r.right + f + 0.06,
        bottom: r.bottom - 0.07,
        top: r.bottom,
    };
    b.on_wall(wall, sill, -depth, 0.12, look.frame);
    if flowers {
        let box_rect = Rect {
            left: r.left - 0.02,
            right: r.right + 0.02,
            bottom: r.bottom - 0.32,
            top: r.bottom - 0.08,
        };
        b.on_wall(wall, box_rect, 0.0, 0.22, look.door);
        let soil = Rect {
            bottom: box_rect.top,
            top: box_rect.top + 0.05,
            ..box_rect
        };
        b.on_wall(wall, soil, 0.13, 0.2, LEAF);
        let count = 5;
        let span = box_rect.right - box_rect.left - 0.1;
        for i in 0..count {
            let u = box_rect.left + 0.05 + span * (f64::from(i) + 0.5) / f64::from(count);
            let color = if i % 2 == 0 { HOT_PINK } else { WHITE };
            let bloom = Rect {
                left: u - 0.045,
                right: u + 0.045,
                bottom: soil.top,
                top: soil.top + 0.09,
            };
            b.on_wall(wall, bloom, 0.12, 0.21, color);
        }
    }
}

/// The door's frame, and on the door its panels and knob (or, on a wide
/// door, the slats of a rolling door) and a little roof over it.
fn door_frame(b: &mut Blocks, wall: &Wall, r: Rect, look: Look, wide: bool) {
    let f = 0.1;
    let depth = 0.14;
    let frame = |b: &mut Blocks, rect: Rect, out: f64| b.on_wall(wall, rect, 0.0, out, look.frame);
    frame(
        b,
        Rect {
            left: r.left - f,
            right: r.left,
            ..r
        },
        0.05,
    );
    frame(
        b,
        Rect {
            left: r.right,
            right: r.right + f,
            ..r
        },
        0.05,
    );
    frame(
        b,
        Rect {
            left: r.left - f - 0.04,
            right: r.right + f + 0.04,
            bottom: r.top,
            top: r.top + f + 0.04,
        },
        0.07,
    );
    let panel = shade(look.door, 0.85);
    if wide {
        let mut v = 0.12;
        while v + 0.1 < r.top {
            let slat = Rect {
                left: r.left + 0.04,
                right: r.right - 0.04,
                bottom: v,
                top: v + 0.1,
            };
            b.on_wall(wall, slat, -depth, -depth + 0.025, panel);
            v += 0.24;
        }
        return;
    }
    let inset = |bottom: f64, top: f64| Rect {
        left: r.left + 0.12,
        right: r.right - 0.12,
        bottom,
        top,
    };
    b.on_wall(wall, inset(0.15, 0.75), -depth, -depth + 0.025, panel);
    b.on_wall(wall, inset(0.9, 1.55), -depth, -depth + 0.025, panel);
    let knob_u = r.right - 0.13;
    let knob = Rect {
        left: knob_u - 0.04,
        right: knob_u + 0.04,
        bottom: 0.8,
        top: 0.88,
    };
    b.on_wall(wall, knob, -depth, -depth + 0.07, LEMON);
    // The little roof over the door.
    let middle = (r.left + r.right) * 0.5;
    let base = r.top + f + 0.1;
    b.raised(
        [
            wall.at(middle - 0.75, base, 0.0),
            wall.at(middle + 0.75, base, 0.0),
            wall.at(middle + 0.75, base - 0.2, 0.55),
            wall.at(middle - 0.75, base - 0.2, 0.55),
        ],
        [0.0, 0.07, 0.0],
        look.roof,
        shade(look.roof, 0.7),
        look.trim,
    );
}

fn sign_shape(sign: Sign, at: Vec3) -> Field {
    match sign {
        Sign::Heart => heart(at, 0.9, 0.12),
        Sign::Bow => smooth_union(
            0.05,
            vec![
                ellipsoid(add(at, [0.28, 0.0, 0.0]), [0.3, 0.2, 0.12]),
                ellipsoid(add(at, [-0.28, 0.0, 0.0]), [0.3, 0.2, 0.12]),
                ellipsoid(at, [0.12, 0.14, 0.15]),
            ],
        ),
        Sign::Wheel => union(vec![ring_z(at, 0.34, 0.1), ellipsoid(at, [0.1, 0.1, 0.1])]),
        Sign::Ring => union(vec![
            ring_z(add(at, [0.0, -0.12, 0.0]), 0.28, 0.08),
            ellipsoid(add(at, [0.0, 0.26, 0.0]), [0.16, 0.14, 0.12]),
        ]),
        Sign::Wings => union(vec![
            ellipsoid(at, [0.12, 0.12, 0.3]),
            ellipsoid(add(at, [0.0, 0.0, 0.02]), [0.55, 0.05, 0.12]),
            ellipsoid(add(at, [0.0, 0.14, -0.2]), [0.03, 0.14, 0.08]),
        ]),
        Sign::Paw => union(vec![
            ellipsoid(add(at, [0.0, -0.1, 0.0]), [0.24, 0.2, 0.12]),
            ellipsoid(add(at, [-0.27, 0.2, 0.0]), [0.1, 0.12, 0.12]),
            ellipsoid(add(at, [-0.09, 0.3, 0.0]), [0.1, 0.12, 0.12]),
            ellipsoid(add(at, [0.09, 0.3, 0.0]), [0.1, 0.12, 0.12]),
            ellipsoid(add(at, [0.27, 0.2, 0.0]), [0.1, 0.12, 0.12]),
        ]),
    }
}

/// The room inside every house, open toward the camera: a floor about
/// 4.8 m square for a 3 by 3 grid of spots 1.3 m apart, and three walls.
fn sala() -> Vec<Part> {
    let floor = slab([0.0, -0.22, 0.0], [2.4, 0.22, 2.4]);
    let back = slab([0.0, 1.3, -2.4], [2.4, 1.3, 0.22]);
    let left = slab([2.4, 1.3, 0.0], [0.22, 1.3, 2.4]);
    let right = slab([-2.4, 1.3, 0.0], [0.22, 1.3, 2.4]);
    let field = union(vec![floor, back, left, right]);
    let boards = both(below(0.02), stripes(0, 0.6, 0.3));
    let regions = [
        (boards, WOOD),
        (below(0.02), WOOD_LIGHT),
        (below(0.25), WHITE),
        (both(above(1.6), below(1.75)), PINK),
    ];
    solid(
        &field,
        [-2.77, -0.47, -2.77],
        [2.77, 2.83, 2.77],
        0.3,
        &regions,
        CREAM,
    )
}

fn cama_nuvem() -> Vec<Part> {
    let frame = slab([0.0, 0.18, 0.0], [0.48, 0.18, 0.72]);
    let headboard = slab([0.0, 0.5, -0.7], [0.48, 0.5, 0.06]);
    let puffs: Vec<Field> = (0..4)
        .flat_map(|i| {
            [-0.2, 0.2].map(|x| {
                let z = -0.25 + 0.27 * f64::from(i);
                ellipsoid([x, 0.4, z], [0.26, 0.12, 0.2])
            })
        })
        .collect();
    let blanket = smooth_union(0.06, puffs);
    let pillow = ellipsoid([0.0, 0.45, -0.5], [0.32, 0.1, 0.15]);
    let field = union(vec![
        frame,
        headboard.clone(),
        blanket.clone(),
        pillow.clone(),
    ]);
    let regions = [
        (grown(pillow, 0.01), WHITE),
        (grown(blanket, 0.01), SKY_BLUE),
        (grown(headboard, 0.01), PINK),
    ];
    solid(
        &field,
        [-0.6, -0.05, -0.85],
        [0.6, 1.1, 0.85],
        0.055,
        &regions,
        WHITE,
    )
}

fn sofa_coracao() -> Vec<Part> {
    let seat = slab([0.0, 0.22, 0.05], [0.55, 0.22, 0.32]);
    let back = heart([0.0, 0.72, -0.25], 1.15, 0.1);
    let arms = union(vec![
        ellipsoid([0.52, 0.42, 0.05], [0.1, 0.14, 0.3]),
        ellipsoid([-0.52, 0.42, 0.05], [0.1, 0.14, 0.3]),
    ]);
    let field = smooth_union(0.04, vec![seat, back.clone(), arms]);
    let regions = [(grown(back, 0.01), PINK)];
    solid(
        &field,
        [-0.75, -0.05, -0.45],
        [0.75, 1.35, 0.45],
        0.05,
        &regions,
        HOT_PINK,
    )
}

/// Her wardrobe: 1 m wide, 1.7 m tall and 0.45 m deep, two pink doors.
fn guarda_roupa() -> Vec<Part> {
    let body = slab([0.0, 0.85, 0.0], [0.5, 0.85, 0.225]);
    let knobs: Vec<Field> = [0.06, -0.06]
        .into_iter()
        .map(|x| ellipsoid([x, 0.95, 0.235], [0.035, 0.035, 0.03]))
        .collect();
    let knobs = union(knobs);
    let crown = heart([0.0, 1.86, 0.0], 0.28, 0.07);
    let doors = union(
        [0.245, -0.245]
            .into_iter()
            .map(|x| slab([x, 0.88, 0.21], [0.2, 0.7, 0.04]))
            .collect(),
    );
    let field = union(vec![body, knobs.clone(), crown.clone()]);
    let regions = [
        (grown(knobs, 0.005), HOT_PINK),
        (grown(crown, 0.005), HOT_PINK),
        (doors, PINK),
    ];
    solid(
        &field,
        [-0.6, -0.05, -0.32],
        [0.6, 2.05, 0.32],
        0.035,
        &regions,
        WHITE,
    )
}

/// The table she plans her decorating at: 0.6 m across, 0.8 m long (along
/// z), with a lilac notebook and a vase on it.
fn mesa_projetos() -> Vec<Part> {
    let top = slab([0.0, 0.66, 0.0], [0.3, 0.04, 0.4]);
    let legs: Vec<Field> = [[0.24, 0.33], [-0.24, 0.33], [0.24, -0.33], [-0.24, -0.33]]
        .into_iter()
        .map(|[x, z]| round_cone([x, 0.0, z], [x, 0.64, z], 0.035, 0.035))
        .collect();
    let notebook = slab([0.02, 0.715, 0.1], [0.13, 0.016, 0.17]);
    let vase = ellipsoid([-0.02, 0.78, -0.24], [0.07, 0.09, 0.07]);
    let flower = ellipsoid([-0.02, 0.9, -0.24], [0.06, 0.05, 0.06]);
    let field = union(vec![
        smooth_union(0.03, vec![top, union(legs)]),
        notebook.clone(),
        vase.clone(),
        flower.clone(),
    ]);
    let regions = [
        (grown(notebook, 0.005), LILAC),
        (grown(vase, 0.005), MINT),
        (grown(flower, 0.005), HOT_PINK),
    ];
    solid(
        &field,
        [-0.4, -0.05, -0.5],
        [0.4, 1.0, 0.5],
        0.03,
        &regions,
        WOOD_LIGHT,
    )
}

fn mesinha_cha() -> Vec<Part> {
    let top = both(
        ellipsoid([0.0, 0.5, 0.0], [0.42, 0.06, 0.42]),
        both(above(0.46), below(0.54)),
    );
    let leg = both(
        round_cone([0.0, 0.0, 0.0], [0.0, 0.5, 0.0], 0.14, 0.05),
        above(0.0),
    );
    let pot = ellipsoid([0.08, 0.64, 0.0], [0.1, 0.09, 0.1]);
    let spout = round_cone([0.15, 0.64, 0.0], [0.24, 0.72, 0.0], 0.03, 0.015);
    let cup = ellipsoid([-0.18, 0.58, 0.1], [0.05, 0.04, 0.05]);
    let field = union(vec![
        smooth_union(0.04, vec![top, leg]),
        smooth_union(0.02, vec![pot.clone(), spout.clone()]),
        cup.clone(),
    ]);
    let regions = [
        (grown(pot, 0.01), PINK),
        (grown(spout, 0.005), PINK),
        (grown(cup, 0.005), WHITE),
    ];
    solid(
        &field,
        [-0.5, -0.05, -0.5],
        [0.5, 0.8, 0.5],
        0.03,
        &regions,
        WOOD_LIGHT,
    )
}

fn luminaria_lua() -> Vec<Part> {
    let base = ellipsoid([0.0, 0.04, 0.0], [0.2, 0.05, 0.2]);
    let stem = round_cone([0.0, 0.05, 0.0], [0.0, 1.0, 0.0], 0.03, 0.03);
    let moon = minus(
        ellipsoid([0.0, 1.2, 0.0], [0.24, 0.24, 0.12]),
        ellipsoid([0.13, 1.27, 0.0], [0.2, 0.2, 0.2]),
    );
    let field = union(vec![smooth_union(0.03, vec![base, stem]), moon.clone()]);
    let regions = [(grown(moon, 0.01), LEMON)];
    solid(
        &field,
        [-0.3, -0.05, -0.3],
        [0.3, 1.5, 0.3],
        0.025,
        &regions,
        WHITE,
    )
}

fn plantinha() -> Vec<Part> {
    let pot = both(
        round_cone([0.0, 0.0, 0.0], [0.0, 0.32, 0.0], 0.16, 0.22),
        both(below(0.34), above(0.0)),
    );
    let leaves: Vec<Field> = [
        ([0.0, 0.62, 0.0], [0.14, 0.28, 0.14]),
        ([0.17, 0.5, 0.05], [0.12, 0.2, 0.1]),
        ([-0.16, 0.52, -0.04], [0.12, 0.22, 0.1]),
        ([0.02, 0.48, 0.17], [0.1, 0.18, 0.12]),
    ]
    .into_iter()
    .map(|(center, radii)| ellipsoid(center, radii))
    .collect();
    let leaves = smooth_union(0.04, leaves);
    let field = union(vec![pot.clone(), leaves]);
    let regions = [(grown(pot, 0.01), TERRACOTTA)];
    solid(
        &field,
        [-0.35, -0.05, -0.35],
        [0.35, 0.95, 0.35],
        0.035,
        &regions,
        LEAF,
    )
}

fn tapete_redondo() -> Vec<Part> {
    let rug = ellipsoid([0.0, 0.0, 0.0], [0.58, 0.07, 0.58]);
    let rings: Field = Rc::new(|p| {
        let r = (p[0] * p[0] + p[2] * p[2]).sqrt() / 0.2;
        (r - r.round_ties_even()).abs() * 0.2 - 0.04
    });
    let field = both(rug, above(0.0));
    let regions = [(rings, HOT_PINK)];
    solid(
        &field,
        [-0.65, -0.06, -0.65],
        [0.65, 0.12, 0.65],
        0.05,
        &regions,
        PASTEL,
    )
}

fn estante_livros() -> Vec<Part> {
    let case = slab([0.0, 0.8, 0.0], [0.5, 0.8, 0.2]);
    let shelves = [0.42, 0.9, 1.38];
    let books: Vec<Field> = shelves
        .iter()
        .map(|&y| slab([0.0, y + 0.18, 0.12], [0.42, 0.18, 0.12]))
        .collect();
    let books = union(books);
    let field = union(vec![case, books.clone()]);
    let regions = [
        (
            both(grown(books.clone(), 0.01), stripes(0, 0.18, 0.09)),
            HOT_PINK,
        ),
        (grown(books, 0.01), LILAC),
    ];
    solid(
        &field,
        [-0.6, -0.05, -0.3],
        [0.6, 1.85, 0.35],
        0.06,
        &regions,
        WOOD,
    )
}

fn penteadeira() -> Vec<Part> {
    let desk = slab([0.0, 0.62, 0.0], [0.5, 0.06, 0.25]);
    let legs: Vec<Field> = [[0.42, 0.18], [-0.42, 0.18], [0.42, -0.18], [-0.42, -0.18]]
        .into_iter()
        .map(|[x, z]| round_cone([x, 0.0, z], [x, 0.6, z], 0.04, 0.04))
        .collect();
    let mirror = ellipsoid([0.0, 1.08, -0.18], [0.3, 0.38, 0.04]);
    let glass = ellipsoid([0.0, 1.08, -0.14], [0.24, 0.31, 0.03]);
    let field = union(vec![desk, union(legs), mirror.clone()]);
    let regions = [(glass, GLASS), (grown(mirror, 0.01), PINK)];
    solid(
        &field,
        [-0.6, -0.05, -0.35],
        [0.6, 1.55, 0.35],
        0.035,
        &regions,
        WHITE,
    )
}

/// Where every pet's parts are, in its own coordinates.
const PET_BODY: (Vec3, Vec3) = ([0.0, 0.2, -0.02], [0.13, 0.11, 0.19]);
const PET_HEAD: Vec3 = [0.0, 0.36, 0.17];
const PET_HEAD_RADII: Vec3 = [0.13, 0.115, 0.115];
const PET_NECK: Vec3 = [0.0, 0.28, 0.12];

fn pet_body() -> Field {
    ellipsoid(PET_BODY.0, PET_BODY.1)
}

#[derive(Clone, Copy)]
enum Ears {
    Pointy,
    Floppy,
    Long,
}

/// A small four-legged pet, about 50 cm long, facing +Z.
fn pet(fur: Color, ears: Ears, detail: Color) -> Vec<Part> {
    let head = ellipsoid(PET_HEAD, PET_HEAD_RADII);
    let legs: Vec<Field> = [[0.07, 0.1], [-0.07, 0.1], [0.07, -0.13], [-0.07, -0.13]]
        .into_iter()
        .map(|[x, z]| round_cone([x, 0.03, z], [x, 0.18, z], 0.04, 0.045))
        .collect();
    let (ear_fields, tail): (Vec<Field>, Field) = match ears {
        Ears::Pointy => (
            [1.0, -1.0]
                .map(|side| {
                    round_cone(
                        add(PET_HEAD, [side * 0.07, 0.07, -0.01]),
                        add(PET_HEAD, [side * 0.09, 0.17, -0.02]),
                        0.045,
                        0.01,
                    )
                })
                .to_vec(),
            round_cone([0.0, 0.24, -0.18], [0.0, 0.42, -0.26], 0.03, 0.025),
        ),
        Ears::Floppy => (
            [1.0, -1.0]
                .map(|side| {
                    ellipsoid(
                        add(PET_HEAD, [side * 0.12, -0.02, -0.01]),
                        [0.035, 0.09, 0.06],
                    )
                })
                .to_vec(),
            round_cone([0.0, 0.25, -0.18], [0.0, 0.36, -0.24], 0.03, 0.02),
        ),
        Ears::Long => (
            [1.0, -1.0]
                .map(|side| {
                    ellipsoid(
                        add(PET_HEAD, [side * 0.05, 0.19, -0.03]),
                        [0.04, 0.13, 0.025],
                    )
                })
                .to_vec(),
            ellipsoid([0.0, 0.24, -0.21], [0.06, 0.06, 0.06]),
        ),
    };
    let snout = ellipsoid(add(PET_HEAD, [0.0, -0.04, 0.1]), [0.06, 0.045, 0.04]);
    let field = smooth_union(
        0.03,
        vec![
            pet_body(),
            head,
            union(legs),
            union(ear_fields.clone()),
            tail,
            snout.clone(),
        ],
    );
    let inner_ears = union(
        ear_fields
            .into_iter()
            .map(|ear| grown(ear, -0.012))
            .collect(),
    );
    let regions = [
        (grown(snout, 0.008), detail),
        (both(inner_ears, above(PET_HEAD[1] + 0.06)), PINK),
    ];
    let eyes: Vec<Geometry> = [1.0, -1.0]
        .map(|side| {
            bead(
                add(PET_HEAD, [side * 0.055, 0.03, 0.1]),
                [0.022, 0.026, 0.016],
            )
        })
        .to_vec();
    let nose = bead(add(PET_HEAD, [0.0, -0.025, 0.145]), [0.016, 0.012, 0.01]);
    vec![part(
        "body",
        [0.0; 3],
        vec![
            painted(
                &field,
                [-0.25, -0.02, -0.35],
                [0.25, 0.7, 0.35],
                0.022,
                &regions,
                fur,
            ),
            (
                "bead",
                crate::items::merge(vec![eyes[0].clone(), eyes[1].clone(), nose]),
            ),
        ],
    )]
}

fn coleira_coracao() -> Vec<Part> {
    let tilt = 0.5;
    let collar: Field = {
        let ring = ring_y([0.0; 3], 0.085, 0.016);
        Rc::new(move |p| {
            // Tilted forward around X, like a neck leaning out.
            let q = [p[0] - PET_NECK[0], p[1] - PET_NECK[1], p[2] - PET_NECK[2]];
            let (c, s) = (crate::sdf::cos(tilt), crate::sdf::sin(tilt));
            ring([q[0], c * q[1] + s * q[2], -s * q[1] + c * q[2]])
        })
    };
    let tag = heart(add(PET_NECK, [0.0, -0.08, 0.08]), 0.08, 0.012);
    let field = union(vec![collar, tag.clone()]);
    let regions = [(grown(tag, 0.005), LEMON)];
    solid(
        &field,
        [-0.15, 0.1, -0.05],
        [0.15, 0.45, 0.3],
        0.012,
        &regions,
        HOT_PINK,
    )
}

fn lacinho_pet() -> Vec<Part> {
    let at = add(PET_HEAD, [0.07, 0.1, 0.02]);
    let field = smooth_union(
        0.015,
        vec![
            ellipsoid(add(at, [0.045, 0.0, 0.0]), [0.05, 0.032, 0.02]),
            ellipsoid(add(at, [-0.045, 0.0, 0.0]), [0.05, 0.032, 0.02]),
            ellipsoid(at, [0.02, 0.022, 0.025]),
        ],
    );
    let knot = ellipsoid(at, [0.022, 0.024, 0.028]);
    let regions = [(knot, PINK)];
    solid(
        &field,
        add(at, [-0.12, -0.08, -0.08]),
        add(at, [0.12, 0.08, 0.08]),
        0.008,
        &regions,
        HOT_PINK,
    )
}

fn capinha_pet() -> Vec<Part> {
    let cape = smooth_both(
        0.02,
        grown(pet_body(), 0.018),
        smooth_both(0.02, above(0.19), below(0.36)),
    );
    let cape = minus(cape, ellipsoid(PET_HEAD, add(PET_HEAD_RADII, [0.01; 3])));
    let regions = [(dots(0.07, 0.016, [0.0; 3]), WHITE)];
    solid(
        &cape,
        [-0.2, 0.1, -0.3],
        [0.2, 0.4, 0.25],
        0.018,
        &regions,
        LILAC,
    )
}

fn chapeuzinho_pet() -> Vec<Part> {
    let base = add(PET_HEAD, [0.0, 0.08, 0.0]);
    let cone = round_cone(base, add(base, [0.0, 0.17, 0.0]), 0.065, 0.01);
    let pompom = ellipsoid(add(base, [0.0, 0.18, 0.0]), [0.028, 0.028, 0.028]);
    let field = union(vec![cone, pompom.clone()]);
    let regions = [
        (grown(pompom, 0.005), WHITE),
        (stripes(1, 0.05, 0.022), LEMON),
    ];
    solid(
        &field,
        add(base, [-0.1, -0.08, -0.1]),
        add(base, [0.1, 0.25, 0.1]),
        0.014,
        &regions,
        MINT,
    )
}
