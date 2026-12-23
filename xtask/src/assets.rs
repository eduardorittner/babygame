//! `cargo xtask assets`: writes the 3D models in `assets/`, generated from
//! code: `character.gltf` (the player, see `character.rs`) and
//! `items.gltf` (outfits, accessories and vehicles, see `items.rs`), each
//! with its `.bin`.
//!
//! The output is byte-for-byte reproducible on every machine. With
//! `--check`, which `./scripts/check.sh` runs, nothing is written and it
//! fails if the committed files differ from what the code generates.

use std::path::Path;
use std::process::ExitCode;

use crate::character::{self, Part};
use crate::items;
use crate::json::Json;
use crate::sdf::{Color, Geometry};
use crate::village;

/// macroquad draws at most 4999 indices per call; bigger meshes are split.
const INDICES_PER_PRIMITIVE_MAX: usize = 4998;

const ARRAY_BUFFER: u64 = 34962;
const ELEMENT_ARRAY_BUFFER: u64 = 34963;
const UNSIGNED_BYTE: u64 = 5121;
const UNSIGNED_SHORT: u64 = 5123;
const FLOAT: u64 = 5126;

/// Generates the assets; with `check`, only compares them with the files.
pub fn run(workspace: &Path, check: bool) -> ExitCode {
    let assets = workspace.join("assets");
    let (character_gltf, character_bin) = build(
        &character::MATERIALS,
        vec![("character", character::parts())],
        "character",
    );
    let (items_gltf, items_bin) = build(&items::MATERIALS, items::models(), "items");
    let (village_gltf, village_bin) = build(&village::MATERIALS, village::models(), "village");
    let outputs = [
        (assets.join("character.gltf"), character_gltf),
        (assets.join("character.bin"), character_bin),
        (assets.join("items.gltf"), items_gltf),
        (assets.join("items.bin"), items_bin),
        (assets.join("village.gltf"), village_gltf),
        (assets.join("village.bin"), village_bin),
    ];
    if check {
        let mut stale = false;
        for (path, data) in &outputs {
            if std::fs::read(path).ok().as_ref() != Some(data) {
                eprintln!("stale: {} (run: cargo xtask assets)", path.display());
                stale = true;
            }
        }
        return if stale {
            ExitCode::FAILURE
        } else {
            ExitCode::SUCCESS
        };
    }
    for (path, data) in &outputs {
        if let Err(error) = std::fs::write(path, data) {
            eprintln!("cannot write {}: {error}", path.display());
            return ExitCode::FAILURE;
        }
        println!("wrote {} ({} B)", path.display(), data.len());
    }
    ExitCode::SUCCESS
}

/// Splits a mesh into pieces small enough for one draw call each.
fn split(geometry: Geometry) -> Vec<Geometry> {
    if geometry.indices.len() <= INDICES_PER_PRIMITIVE_MAX {
        return vec![geometry];
    }
    geometry
        .indices
        .chunks(INDICES_PER_PRIMITIVE_MAX)
        .map(|chunk| {
            // Vertices in order of first use, renumbered from 0.
            let mut order: Vec<u32> = Vec::new();
            let mut remap = std::collections::HashMap::new();
            let indices = chunk
                .iter()
                .map(|&index| {
                    *remap.entry(index).or_insert_with(|| {
                        order.push(index);
                        u32::try_from(order.len() - 1).expect("a chunk is small")
                    })
                })
                .collect();
            let pick = |values: &[[f64; 3]]| order.iter().map(|&i| values[i as usize]).collect();
            Geometry {
                positions: pick(&geometry.positions),
                normals: pick(&geometry.normals),
                indices,
                colors: geometry.colors.as_deref().map(pick),
            }
        })
        .collect()
}

struct Writer {
    blob: Vec<u8>,
    views: Vec<Json>,
    accessors: Vec<Json>,
}

impl Writer {
    fn view(&mut self, data: &[u8], target: u64) -> u64 {
        while !self.blob.len().is_multiple_of(4) {
            self.blob.push(0);
        }
        self.views.push(Json::object([
            ("buffer", Json::Int(0)),
            ("byteOffset", Json::Int(self.blob.len() as u64)),
            ("byteLength", Json::Int(data.len() as u64)),
            ("target", Json::Int(target)),
        ]));
        self.blob.extend_from_slice(data);
        self.views.len() as u64 - 1
    }

    fn accessor(&mut self, fields: Vec<(&str, Json)>) -> u64 {
        self.accessors.push(Json::object(fields));
        self.accessors.len() as u64 - 1
    }
}

fn floats(values: &[[f64; 3]]) -> Vec<u8> {
    values
        .iter()
        .flatten()
        .flat_map(|&v| (v as f32).to_le_bytes())
        .collect()
}

/// One glTF document holding `models`: each is a root node named after
/// it, whose children are its parts. A part without pieces is an empty
/// node, a marker (a vehicle's seat). The buffer is `<name>.bin`.
fn build(
    materials: &[(&str, Color)],
    models: Vec<(&str, Vec<Part>)>,
    name: &str,
) -> (Vec<u8>, Vec<u8>) {
    let bin_name = format!("{name}.bin");
    let mut writer = Writer {
        blob: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let mut meshes = Vec::new();
    let mut nodes: Vec<Json> = Vec::new();
    let mut roots = Vec::new();
    for (model, parts) in models {
        let root = nodes.len();
        roots.push(root);
        // Filled in below, once the children's indices are known.
        nodes.push(Json::Bool(false));
        for part in parts {
            nodes.push(part_node(&mut writer, &mut meshes, materials, part));
        }
        nodes[root] = Json::object([
            ("name", Json::string(model)),
            (
                "children",
                Json::Array(
                    (root as u64 + 1..nodes.len() as u64)
                        .map(Json::Int)
                        .collect(),
                ),
            ),
        ]);
    }
    let materials: Vec<Json> = materials
        .iter()
        .map(|&(name, color)| {
            let mut base: Vec<Json> = color.iter().map(|&v| Json::f64(v)).collect();
            base.push(Json::f64(1.0));
            Json::object([
                ("name", Json::string(name)),
                (
                    "pbrMetallicRoughness",
                    Json::object([
                        ("baseColorFactor", Json::Array(base)),
                        ("metallicFactor", Json::f64(0.0)),
                        ("roughnessFactor", Json::f64(0.8)),
                    ]),
                ),
            ])
        })
        .collect();
    let document = Json::object([
        (
            "asset",
            Json::object([
                ("version", Json::string("2.0")),
                ("generator", Json::string("babygame cargo xtask assets")),
            ]),
        ),
        ("scene", Json::Int(0)),
        (
            "scenes",
            Json::Array(vec![Json::object([
                ("name", Json::string(name)),
                (
                    "nodes",
                    Json::Array(roots.iter().map(|&i| Json::Int(i as u64)).collect()),
                ),
            ])]),
        ),
        ("nodes", Json::Array(nodes)),
        ("meshes", Json::Array(meshes)),
        ("materials", Json::Array(materials)),
        ("accessors", Json::Array(writer.accessors)),
        ("bufferViews", Json::Array(writer.views)),
        (
            "buffers",
            Json::Array(vec![Json::object([
                ("uri", Json::string(&bin_name)),
                ("byteLength", Json::Int(writer.blob.len() as u64)),
            ])]),
        ),
    ]);
    (document.pretty().into_bytes(), writer.blob)
}

/// Writes a part's mesh, if it has pieces, and returns its node.
fn part_node(
    writer: &mut Writer,
    meshes: &mut Vec<Json>,
    materials: &[(&str, Color)],
    part: Part,
) -> Json {
    let translation = (
        "translation",
        Json::Array(part.translation.iter().map(|&v| Json::f64(v)).collect()),
    );
    if part.pieces.is_empty() {
        return Json::object([("name", Json::string(part.name)), translation]);
    }
    {
        let mut primitives = Vec::new();
        for (material, geometry) in part.pieces {
            for piece in split(geometry) {
                let name = part.name;
                assert_eq!(
                    piece.colors.is_some(),
                    material == "painted",
                    "{name}: paint exactly the painted parts"
                );
                assert!(
                    piece.indices.len() < 5000,
                    "{name}: macroquad draws at most 4999 indices per call"
                );
                let indices: Vec<u16> = piece
                    .indices
                    .iter()
                    .map(|&i| u16::try_from(i).expect("16-bit indices"))
                    .collect();
                let count = piece.positions.len() as u64;
                let position_view = writer.view(&floats(&piece.positions), ARRAY_BUFFER);
                let normal_view = writer.view(&floats(&piece.normals), ARRAY_BUFFER);
                let index_bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
                let index_view = writer.view(&index_bytes, ELEMENT_ARRAY_BUFFER);
                // Bounds as the float32 values actually stored, as the spec requires.
                let bound = |pick: fn(f32, f32) -> f32| {
                    Json::Array(
                        (0..3)
                            .map(|axis| {
                                let stored = piece.positions.iter().map(|p| p[axis] as f32);
                                Json::f32(stored.reduce(pick).expect("a mesh has vertices"))
                            })
                            .collect(),
                    )
                };
                let position = writer.accessor(vec![
                    ("bufferView", Json::Int(position_view)),
                    ("componentType", Json::Int(FLOAT)),
                    ("count", Json::Int(count)),
                    ("type", Json::string("VEC3")),
                    ("min", bound(f32::min)),
                    ("max", bound(f32::max)),
                ]);
                let normal = writer.accessor(vec![
                    ("bufferView", Json::Int(normal_view)),
                    ("componentType", Json::Int(FLOAT)),
                    ("count", Json::Int(count)),
                    ("type", Json::string("VEC3")),
                ]);
                let mut attributes = vec![
                    ("POSITION", Json::Int(position)),
                    ("NORMAL", Json::Int(normal)),
                ];
                if let Some(colors) = &piece.colors {
                    // Normalized bytes (RGBA, as vertex data must be 4-byte
                    // aligned): a quarter of the size of floats, and plenty
                    // for flat colors.
                    let rgba: Vec<u8> = colors
                        .iter()
                        .flat_map(|c| {
                            let byte = |v: f64| (v * 255.0).round_ties_even() as u8;
                            [byte(c[0]), byte(c[1]), byte(c[2]), 255]
                        })
                        .collect();
                    let color_view = writer.view(&rgba, ARRAY_BUFFER);
                    let color = writer.accessor(vec![
                        ("bufferView", Json::Int(color_view)),
                        ("componentType", Json::Int(UNSIGNED_BYTE)),
                        ("normalized", Json::Bool(true)),
                        ("count", Json::Int(count)),
                        ("type", Json::string("VEC4")),
                    ]);
                    attributes.push(("COLOR_0", Json::Int(color)));
                }
                let index = writer.accessor(vec![
                    ("bufferView", Json::Int(index_view)),
                    ("componentType", Json::Int(UNSIGNED_SHORT)),
                    ("count", Json::Int(indices.len() as u64)),
                    ("type", Json::string("SCALAR")),
                ]);
                let material_index = materials
                    .iter()
                    .position(|&(m, _)| m == material)
                    .expect("a known material");
                primitives.push(Json::object([
                    ("attributes", Json::object(attributes)),
                    ("indices", Json::Int(index)),
                    ("material", Json::Int(material_index as u64)),
                ]));
            }
        }
        meshes.push(Json::object([
            ("name", Json::string(part.name)),
            ("primitives", Json::Array(primitives)),
        ]));
    }
    Json::object([
        ("name", Json::string(part.name)),
        ("mesh", Json::Int(meshes.len() as u64 - 1)),
        translation,
    ])
}
