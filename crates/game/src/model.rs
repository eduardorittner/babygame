//! The 3D models, loaded from glTF 2.0: the player (`assets/character.gltf`)
//! and the items (`assets/items.gltf`, one root node per item, named after
//! its key in `babygame_core::gear::ITEMS`).
//!
//! The files are embedded in the binary, so the game needs no extra
//! download and works offline. The model is split into named parts with
//! their origins at the joints; the renderer poses a part by rotating it
//! around that origin (see `render::pose`).

use macroquad::prelude::*;

const GLTF: &[u8] = include_bytes!("../../../assets/character.gltf");
const BIN: &[u8] = include_bytes!("../../../assets/character.bin");
const ITEMS_GLTF: &[u8] = include_bytes!("../../../assets/items.gltf");
const ITEMS_BIN: &[u8] = include_bytes!("../../../assets/items.bin");
const VILLAGE_GLTF: &[u8] = include_bytes!("../../../assets/village.gltf");
const VILLAGE_BIN: &[u8] = include_bytes!("../../../assets/village.bin");

/// macroquad clamps a single draw call at 5000 indices.
pub const PRIMITIVE_INDICES_MAX: usize = 4_999;
/// The material of the painted body surfaces (see `xtask/src/character.rs`).
const OUTLINED_MATERIAL: &str = "painted";
/// Bounds the node walk: a handful of parts per model.
const NODES_MAX: usize = 128;

pub struct Primitive {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u16>,
    /// One per vertex, sRGB, ready for macroquad's vertex colors: the
    /// material's base color times the vertex color (COLOR_0), if any.
    pub colors: Vec<[f32; 3]>,
    /// The smooth body surfaces get a cartoon outline; small details on top
    /// (eye shines, nose, flowers) would only be smudged by one.
    pub outlined: bool,
}

pub struct Part {
    pub name: String,
    /// Index into `Model::parts`; parents always come before children.
    pub parent: Option<usize>,
    /// The node's own transform (its rest pose) relative to its parent.
    pub local: Mat4,
    pub primitives: Vec<Primitive>,
}

pub struct Model {
    pub parts: Vec<Part>,
}

impl Model {
    pub fn character() -> Model {
        // The asset is compiled in, so a broken one is a build bug, caught
        // by the test below before it can ship.
        load(GLTF, BIN, "character.bin").expect("assets/character.gltf is valid")
    }

    pub fn items() -> Model {
        load(ITEMS_GLTF, ITEMS_BIN, "items.bin").expect("assets/items.gltf is valid")
    }

    /// Houses, the room, furniture, pets and pet accessories.
    pub fn village() -> Model {
        load(VILLAGE_GLTF, VILLAGE_BIN, "village.bin").expect("assets/village.gltf is valid")
    }

    /// The parts directly under the root node named `name`.
    pub fn children_of<'a>(&'a self, name: &str) -> impl Iterator<Item = (usize, &'a Part)> {
        let root = self
            .parts
            .iter()
            .position(|part| part.parent.is_none() && part.name == name);
        self.parts
            .iter()
            .enumerate()
            .filter(move |(_, part)| root.is_some() && part.parent == root)
    }
}

pub fn load(gltf_bytes: &[u8], bin: &[u8], bin_uri: &str) -> Result<Model, String> {
    let gltf = gltf::Gltf::from_slice(gltf_bytes).map_err(|error| error.to_string())?;
    for buffer in gltf.buffers() {
        match buffer.source() {
            gltf::buffer::Source::Uri(uri) if uri == bin_uri && buffer.length() == bin.len() => {}
            _ => {
                return Err(format!(
                    "buffer {} is not the embedded {bin_uri}",
                    buffer.index()
                ))
            }
        }
    }
    let scene = gltf.default_scene().ok_or("no default scene")?;

    // Depth-first, parents before children, with an explicit stack.
    let mut parts = Vec::new();
    let mut stack: Vec<(gltf::Node, Option<usize>)> =
        scene.nodes().map(|node| (node, None)).collect();
    while let Some((node, parent)) = stack.pop() {
        if parts.len() >= NODES_MAX {
            return Err(format!("more than {NODES_MAX} nodes"));
        }
        let primitives = match node.mesh() {
            Some(mesh) => mesh
                .primitives()
                .map(|primitive| read_primitive(&primitive, bin))
                .collect::<Result<_, _>>()?,
            None => Vec::new(),
        };
        let index = parts.len();
        parts.push(Part {
            name: node.name().unwrap_or_default().to_owned(),
            parent,
            local: Mat4::from_cols_array_2d(&node.transform().matrix()),
            primitives,
        });
        stack.extend(node.children().map(|child| (child, Some(index))));
    }
    Ok(Model { parts })
}

fn read_primitive(primitive: &gltf::Primitive, bin: &[u8]) -> Result<Primitive, String> {
    if primitive.mode() != gltf::mesh::Mode::Triangles {
        return Err("only triangle meshes are supported".to_owned());
    }
    let reader = primitive.reader(|_| Some(bin));
    let positions: Vec<Vec3> = reader
        .read_positions()
        .ok_or("missing POSITION")?
        .map(Vec3::from)
        .collect();
    let normals: Vec<Vec3> = reader
        .read_normals()
        .ok_or("missing NORMAL")?
        .map(Vec3::from)
        .collect();
    if normals.len() != positions.len() {
        return Err("POSITION and NORMAL counts differ".to_owned());
    }
    let indices: Vec<u32> = reader
        .read_indices()
        .ok_or("missing indices")?
        .into_u32()
        .collect();
    if indices.len() > PRIMITIVE_INDICES_MAX {
        return Err(format!(
            "{} indices in one primitive; split it (max {PRIMITIVE_INDICES_MAX})",
            indices.len()
        ));
    }
    if indices
        .iter()
        .any(|&index| index as usize >= positions.len())
    {
        return Err("index out of range".to_owned());
    }
    let base = primitive
        .material()
        .pbr_metallic_roughness()
        .base_color_factor();
    let vertex_colors: Vec<[f32; 3]> = match reader.read_colors(0) {
        Some(colors) => colors.into_rgb_f32().collect(),
        None => vec![[1.0; 3]; positions.len()],
    };
    if vertex_colors.len() != positions.len() {
        return Err("POSITION and COLOR_0 counts differ".to_owned());
    }
    // glTF colors are linear; the screen expects sRGB.
    let colors = vertex_colors
        .iter()
        .map(|vertex| [0, 1, 2].map(|c| (base[c] * vertex[c]).max(0.0).powf(1.0 / 2.2)))
        .collect();
    Ok(Primitive {
        positions,
        normals,
        indices: indices.into_iter().map(|index| index as u16).collect(),
        colors,
        outlined: primitive.material().name() == Some(OUTLINED_MATERIAL),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_character_loads_with_every_part() {
        let model = Model::character();
        for name in [
            "character",
            "body",
            "head",
            "leg_left",
            "leg_right",
            "arm_left",
            "arm_right",
            "tail",
        ] {
            assert!(
                model.parts.iter().any(|part| part.name == name),
                "missing part {name}"
            );
        }
        for (index, part) in model.parts.iter().enumerate() {
            assert!(
                part.parent.is_none_or(|parent| parent < index),
                "child before its parent"
            );
            if ["body", "head", "leg_left", "arm_left", "tail"].contains(&part.name.as_str()) {
                assert!(part.primitives.iter().any(|primitive| primitive.outlined));
            }
            for primitive in &part.primitives {
                assert!(primitive.indices.len() <= PRIMITIVE_INDICES_MAX);
                assert!(!primitive.indices.is_empty());
                assert_eq!(primitive.colors.len(), primitive.positions.len());
            }
        }
    }

    #[test]
    fn a_foreign_buffer_is_rejected() {
        assert!(load(GLTF, &BIN[1..], "character.bin").is_err());
        assert!(load(GLTF, BIN, "items.bin").is_err());
    }

    /// Every item in the catalog has a model, worn items only name parts
    /// the character has, and vehicles have wheels and a seat.
    #[test]
    fn every_item_has_a_model() {
        use babygame_core::gear::ITEMS;
        use babygame_core::ItemKind;
        let character = Model::character();
        let items = Model::items();
        let village = Model::village();
        for house in [
            babygame_core::HouseId::Home,
            babygame_core::HouseId::Boutique,
            babygame_core::HouseId::Garage,
            babygame_core::HouseId::PetShop,
        ] {
            assert!(village.children_of(house.key()).next().is_some());
        }
        assert!(village.children_of("sala").next().is_some());
        for item in &ITEMS {
            let model = match item.kind {
                ItemKind::Outfit | ItemKind::Accessory | ItemKind::Vehicle => &items,
                ItemKind::Furniture | ItemKind::Pet | ItemKind::PetAccessory => &village,
            };
            let parts: Vec<&Part> = model.children_of(item.key).map(|(_, part)| part).collect();
            assert!(!parts.is_empty(), "no model for {}", item.key);
            for part in &parts {
                for primitive in &part.primitives {
                    assert!(primitive.indices.len() <= PRIMITIVE_INDICES_MAX);
                    assert_eq!(primitive.colors.len(), primitive.positions.len());
                }
            }
            if !matches!(
                item.kind,
                ItemKind::Outfit | ItemKind::Accessory | ItemKind::Vehicle
            ) {
                continue;
            }
            if item.kind == ItemKind::Vehicle {
                assert!(parts.iter().any(|part| part.name == "seat"), "{}", item.key);
                assert!(parts.iter().any(|part| part.name.starts_with("wheel")));
            } else {
                for part in &parts {
                    assert!(
                        character.parts.iter().any(|c| c.name == part.name),
                        "{} is worn on {}, which she does not have",
                        item.key,
                        part.name
                    );
                }
            }
        }
    }
}
