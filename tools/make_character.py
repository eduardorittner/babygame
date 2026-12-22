#!/usr/bin/env python3
"""Builds assets/character.gltf (+ character.bin): the player model.

Standard library only, so anyone can regenerate it. The output is
byte-for-byte reproducible: `./scripts/check.sh` regenerates it and fails
if the committed files differ.

The model is glTF 2.0: meters, +Y up, the character faces +Z. It is made
of named parts whose origins sit at the joints (hips, shoulders, neck), so
the game can swing limbs by rotating a part around its own origin:

    character
      body        dress and torso, origin at the feet
      head        origin at the neck: face, hair, eyes, cheeks
      leg_left    origin at the hip, the limb hangs down -Y
      leg_right
      arm_left    origin at the shoulder
      arm_right

Edit the PARTS at the bottom, or replace the whole file with a model
exported from Blender (File > Export > glTF 2.0) that keeps these names.

Usage:
    python3 tools/make_character.py          # write the assets
    python3 tools/make_character.py --check  # exit 1 if they are stale
"""

import json
import math
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GLTF_PATH = ROOT / "assets" / "character.gltf"
BIN_PATH = ROOT / "assets" / "character.bin"

# Colors are linear RGB, as glTF expects. Picked to read well when shaded.
MATERIALS = {
    "dress": [0.90, 0.22, 0.42],
    "skin": [1.00, 0.70, 0.55],
    "hair": [0.28, 0.13, 0.07],
    "eye": [0.03, 0.02, 0.04],
    "cheek": [1.00, 0.38, 0.45],
    "legging": [0.45, 0.10, 0.25],
    "shoe": [0.98, 0.95, 0.92],
}


def sphere(center, radii, rings=10, segments=16, polar_max=math.pi):
    """An ellipsoid (or a cap of one, with polar_max < pi). Returns
    (positions, normals, indices)."""
    cx, cy, cz = center
    rx, ry, rz = radii
    positions, normals, indices = [], [], []
    for ring in range(rings + 1):
        polar = polar_max * ring / rings
        for segment in range(segments + 1):
            azimuth = 2 * math.pi * segment / segments
            nx = math.sin(polar) * math.sin(azimuth)
            ny = math.cos(polar)
            nz = math.sin(polar) * math.cos(azimuth)
            positions.append((cx + nx * rx, cy + ny * ry, cz + nz * rz))
            # The normal of an ellipsoid scales by the inverse radii.
            gx, gy, gz = nx / rx, ny / ry, nz / rz
            length = math.sqrt(gx * gx + gy * gy + gz * gz)
            normals.append((gx / length, gy / length, gz / length))
    stride = segments + 1
    for ring in range(rings):
        for segment in range(segments):
            a = ring * stride + segment
            b = a + stride
            indices += [a, b, a + 1, a + 1, b, b + 1]
    return positions, normals, indices


def frustum(y_bottom, radius_bottom, y_top, radius_top, segments=20):
    """A cone with its top cut off, closed at both ends, around the Y axis."""
    positions, normals, indices = [], [], []
    slope = (radius_bottom - radius_top) / (y_top - y_bottom)
    side_length = math.sqrt(1 + slope * slope)
    for y, radius in ((y_bottom, radius_bottom), (y_top, radius_top)):
        for segment in range(segments + 1):
            angle = 2 * math.pi * segment / segments
            s, c = math.sin(angle), math.cos(angle)
            positions.append((s * radius, y, c * radius))
            normals.append((s / side_length, slope / side_length, c / side_length))
    stride = segments + 1
    for segment in range(segments):
        a, b = segment, segment + stride
        indices += [a, b, a + 1, a + 1, b, b + 1]
    for y, radius, ny in ((y_bottom, radius_bottom, -1.0), (y_top, radius_top, 1.0)):
        center = len(positions)
        positions.append((0.0, y, 0.0))
        normals.append((0.0, ny, 0.0))
        for segment in range(segments + 1):
            angle = 2 * math.pi * segment / segments
            positions.append((math.sin(angle) * radius, y, math.cos(angle) * radius))
            normals.append((0.0, ny, 0.0))
        for segment in range(segments):
            a, b = center + 1 + segment, center + 2 + segment
            indices += [center, a, b] if ny > 0 else [center, b, a]
    return positions, normals, indices


def limb(length, radius):
    """A capsule hanging from the origin down -Y: a frustum with round ends."""
    positions, normals, indices = frustum(-length + radius, radius, -radius, radius * 1.05)
    for end in (sphere((0, -radius, 0), (radius * 1.05,) * 3, 6, 12),
                sphere((0, -length + radius, 0), (radius,) * 3, 6, 12)):
        offset = len(positions)
        positions += end[0]
        normals += end[1]
        indices += [i + offset for i in end[2]]
    return positions, normals, indices


# Every part: name, translation of its origin, and (material, geometry) pairs.
PARTS = [
    ("body", (0.0, 0.0, 0.0), [
        ("dress", frustum(0.52, 0.34, 1.02, 0.17)),
        ("dress", sphere((0.0, 1.02, 0.0), (0.19, 0.12, 0.16), 6, 16, math.pi / 2)),
    ]),
    ("head", (0.0, 1.12, 0.0), [
        ("skin", sphere((0.0, 0.26, 0.0), (0.27, 0.26, 0.25), 12, 20)),
        # Hair: a cap over the top and back, a bit bigger than the head,
        # tilted back so the face stays clear, plus a bun on top.
        ("hair", sphere((0.0, 0.29, -0.035), (0.29, 0.27, 0.28), 8, 20, math.pi * 0.55)),
        ("hair", sphere((0.0, 0.58, -0.05), (0.11, 0.1, 0.11), 8, 14)),
        ("eye", sphere((-0.09, 0.27, 0.225), (0.035, 0.05, 0.03), 6, 10)),
        ("eye", sphere((0.09, 0.27, 0.225), (0.035, 0.05, 0.03), 6, 10)),
        ("cheek", sphere((-0.16, 0.19, 0.19), (0.045, 0.03, 0.02), 4, 10)),
        ("cheek", sphere((0.16, 0.19, 0.19), (0.045, 0.03, 0.02), 4, 10)),
    ]),
    ("leg_left", (0.11, 0.56, 0.0), [
        ("legging", limb(0.5, 0.075)),
        ("shoe", sphere((0.0, -0.5, 0.04), (0.085, 0.06, 0.12), 6, 12)),
    ]),
    ("leg_right", (-0.11, 0.56, 0.0), [
        ("legging", limb(0.5, 0.075)),
        ("shoe", sphere((0.0, -0.5, 0.04), (0.085, 0.06, 0.12), 6, 12)),
    ]),
    ("arm_left", (0.24, 1.0, 0.0), [
        ("skin", limb(0.42, 0.055)),
    ]),
    ("arm_right", (-0.24, 1.0, 0.0), [
        ("skin", limb(0.42, 0.055)),
    ]),
]


def build():
    material_names = list(MATERIALS)
    document = {
        "asset": {"version": "2.0", "generator": "babygame tools/make_character.py"},
        "scene": 0,
        "scenes": [{"name": "character", "nodes": [0]}],
        "nodes": [{"name": "character", "children": list(range(1, len(PARTS) + 1))}],
        "meshes": [],
        "materials": [
            {
                "name": name,
                "pbrMetallicRoughness": {
                    "baseColorFactor": MATERIALS[name] + [1.0],
                    "metallicFactor": 0.0,
                    "roughnessFactor": 0.8,
                },
            }
            for name in material_names
        ],
        "accessors": [],
        "bufferViews": [],
        "buffers": [],
    }
    blob = bytearray()

    def add_view(data, target):
        while len(blob) % 4:
            blob.append(0)
        document["bufferViews"].append(
            {"buffer": 0, "byteOffset": len(blob), "byteLength": len(data), "target": target}
        )
        blob.extend(data)
        return len(document["bufferViews"]) - 1

    def add_accessor(view, component_type, count, kind, minimum=None, maximum=None):
        accessor = {"bufferView": view, "componentType": component_type, "count": count, "type": kind}
        if minimum is not None:
            accessor["min"], accessor["max"] = minimum, maximum
        document["accessors"].append(accessor)
        return len(document["accessors"]) - 1

    for name, translation, pieces in PARTS:
        primitives = []
        for material, (positions, normals, indices) in pieces:
            assert len(indices) < 5000, f"{name}: macroquad draws at most 4999 indices per call"
            assert max(indices) < 65536
            position_view = add_view(b"".join(struct.pack("<3f", *p) for p in positions), 34962)
            normal_view = add_view(b"".join(struct.pack("<3f", *n) for n in normals), 34962)
            index_view = add_view(struct.pack(f"<{len(indices)}H", *indices), 34963)
            # Bounds as the float32 values actually stored, as the spec requires.
            stored = [struct.unpack("<3f", struct.pack("<3f", *p)) for p in positions]
            minimum = [min(p[axis] for p in stored) for axis in range(3)]
            maximum = [max(p[axis] for p in stored) for axis in range(3)]
            primitives.append({
                "attributes": {
                    "POSITION": add_accessor(position_view, 5126, len(positions), "VEC3", minimum, maximum),
                    "NORMAL": add_accessor(normal_view, 5126, len(normals), "VEC3"),
                },
                "indices": add_accessor(index_view, 5123, len(indices), "SCALAR"),
                "material": material_names.index(material),
            })
        document["meshes"].append({"name": name, "primitives": primitives})
        document["nodes"].append(
            {"name": name, "mesh": len(document["meshes"]) - 1, "translation": list(translation)}
        )

    document["buffers"].append({"uri": BIN_PATH.name, "byteLength": len(blob)})
    text = json.dumps(document, indent=1) + "\n"
    return text.encode(), bytes(blob)


def main():
    gltf, binary = build()
    if "--check" in sys.argv:
        stale = [p for p, data in ((GLTF_PATH, gltf), (BIN_PATH, binary))
                 if not p.exists() or p.read_bytes() != data]
        for path in stale:
            print(f"stale: {path.relative_to(ROOT)} (run python3 tools/make_character.py)")
        sys.exit(1 if stale else 0)
    GLTF_PATH.write_bytes(gltf)
    BIN_PATH.write_bytes(binary)
    print(f"wrote {GLTF_PATH.relative_to(ROOT)} ({len(gltf)} B) and {BIN_PATH.name} ({len(binary)} B)")


if __name__ == "__main__":
    main()
