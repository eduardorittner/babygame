//! Writes `assets/character.gltf` and `assets/character.bin`: the player
//! model, generated from code (see `character.rs`).
//!
//! The output is byte-for-byte reproducible on every machine.
//! `./scripts/check.sh` runs this with `--check`, which fails if the
//! committed files differ from what the code generates.
//!
//! ```text
//! cargo run --release -p babygame-assets            # write the assets
//! cargo run --release -p babygame-assets -- --check # exit 1 if stale
//! ```

mod character;
mod json;
mod sdf;

use std::path::Path;
use std::process::ExitCode;

use json::Json;
use sdf::Geometry;

/// macroquad draws at most 4999 indices per call; bigger meshes are split.
const INDICES_PER_PRIMITIVE_MAX: usize = 4998;

const ARRAY_BUFFER: u64 = 34962;
const ELEMENT_ARRAY_BUFFER: u64 = 34963;
const UNSIGNED_BYTE: u64 = 5121;
const UNSIGNED_SHORT: u64 = 5123;
const FLOAT: u64 = 5126;

const BIN_NAME: &str = "character.bin";

fn main() -> ExitCode {
    let check = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--check") => true,
        Some(other) => {
            eprintln!("usage: make-character [--check]   (unknown argument: {other})");
            return ExitCode::FAILURE;
        }
    };
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace = manifest
        .parent()
        .and_then(Path::parent)
        .expect("crates/assets is two levels deep");
    let assets = workspace.join("assets");
    let (gltf, bin) = build();
    let outputs = [
        (assets.join("character.gltf"), gltf),
        (assets.join(BIN_NAME), bin),
    ];
    if check {
        let mut stale = false;
        for (path, data) in &outputs {
            if std::fs::read(path).ok().as_ref() != Some(data) {
                eprintln!(
                    "stale: {} (run: cargo run --release -p babygame-assets)",
                    path.display()
                );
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

fn build() -> (Vec<u8>, Vec<u8>) {
    let materials = character::MATERIALS;
    let mut writer = Writer {
        blob: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let mut meshes = Vec::new();
    let mut nodes = Vec::new();
    for part in character::parts() {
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
        nodes.push(Json::object([
            ("name", Json::string(part.name)),
            ("mesh", Json::Int(meshes.len() as u64 - 1)),
            (
                "translation",
                Json::Array(part.translation.iter().map(|&v| Json::f64(v)).collect()),
            ),
        ]));
    }
    let root = Json::object([
        ("name", Json::string("character")),
        (
            "children",
            Json::Array((1..=nodes.len() as u64).map(Json::Int).collect()),
        ),
    ]);
    let materials = materials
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
                (
                    "generator",
                    Json::string("babygame crates/assets (make-character)"),
                ),
            ]),
        ),
        ("scene", Json::Int(0)),
        (
            "scenes",
            Json::Array(vec![Json::object([
                ("name", Json::string("character")),
                ("nodes", Json::Array(vec![Json::Int(0)])),
            ])]),
        ),
        (
            "nodes",
            Json::Array(std::iter::once(root).chain(nodes).collect()),
        ),
        ("meshes", Json::Array(meshes)),
        ("materials", Json::Array(materials)),
        ("accessors", Json::Array(writer.accessors)),
        ("bufferViews", Json::Array(writer.views)),
        (
            "buffers",
            Json::Array(vec![Json::object([
                ("uri", Json::string(BIN_NAME)),
                ("byteLength", Json::Int(writer.blob.len() as u64)),
            ])]),
        ),
    ]);
    (document.pretty().into_bytes(), writer.blob)
}
