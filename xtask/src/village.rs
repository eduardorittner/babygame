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
//! These are placeholders in the game's style, simple on purpose: the
//! village works first, prettier models can come later.

use std::rc::Rc;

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
        ("casa", house(PASTEL, PINK, WHITE, Sign::Heart)),
        ("boutique", house(WHITE, LILAC, HOT_PINK, Sign::Bow)),
        ("garagem", house(MINT, STONE, LEMON, Sign::Wheel)),
        ("pet_shop", house(LEMON, WOOD, PINK, Sign::Paw)),
        ("acessorios", house(CREAM, LILAC, HOT_PINK, Sign::Ring)),
        ("hangar", house(SKY_BLUE, WHITE, PINK, Sign::Wings)),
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

/// A house about 4.4 m wide (the game's walls are a 3 m circle): rounded
/// walls, a round roof, a door and two windows at the front, and a sign.
fn house(wall: Color, roof: Color, trim: Color, sign: Sign) -> Vec<Part> {
    let walls = slab([0.0, 1.3, 0.0], [2.2, 1.3, 2.2]);
    let roof_field = both(ellipsoid([0.0, 2.35, 0.0], [2.6, 1.7, 2.6]), above(2.35));
    let at = [0.0, 2.75, 2.25];
    let sign_field: Field = match sign {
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
    };
    let field = union(vec![walls, roof_field.clone(), sign_field.clone()]);
    let door_width = if matches!(sign, Sign::Wheel | Sign::Wings) {
        1.1
    } else {
        0.5
    };
    let door = slab([0.0, 0.8, 2.2], [door_width, 0.8, 0.4]);
    let windows = union(vec![
        ellipsoid([1.35, 1.45, 2.2], [0.38, 0.38, 0.4]),
        ellipsoid([-1.35, 1.45, 2.2], [0.38, 0.38, 0.4]),
    ]);
    let regions = [
        (grown(sign_field, 0.02), trim),
        (grown(roof_field, 0.02), roof),
        (door, trim),
        (windows, GLASS),
        (below(0.25), STONE),
    ];
    solid(
        &field,
        [-2.8, -0.1, -2.8],
        [2.8, 4.4, 2.95],
        0.24,
        &regions,
        wall,
    )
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
