#!/usr/bin/env python3
"""Builds assets/character.gltf (+ character.bin): the player model, a
black kitten with pink markings and a flower crown (an original design).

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
      tail        origin at the base of the tail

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
# "painted" is white: those primitives carry per-vertex colors (COLOR_0).
MATERIALS = {
    "painted": [1.0, 1.0, 1.0],
    "light_pink": [1.00, 0.62, 0.72],
    "pink": [0.92, 0.22, 0.42],
    "eye_ring": [1.00, 0.80, 0.86],
    "eye": [0.02, 0.015, 0.03],
    "shine": [1.0, 1.0, 1.0],
    "mouth": [0.20, 0.06, 0.06],
    "petal_pink": [1.00, 0.55, 0.70],
    "petal_white": [1.00, 0.96, 0.94],
    "flower_center": [1.00, 0.75, 0.10],
}
# Black fur, kept a touch above pure black so the lighting still shows her
# shape.
FUR = (0.035, 0.03, 0.045)
# Her markings (left ear, top of the head, back): a rosy pink, brighter than the light pink muzzle and paws.
PATCH = (0.95, 0.30, 0.50)
LIGHT_PINK = (1.00, 0.62, 0.72)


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


def merge(*geometries):
    positions, normals, indices = [], [], []
    for p, n, i in geometries:
        offset = len(positions)
        positions += p
        normals += n
        indices += [index + offset for index in i]
    return positions, normals, indices


def transform(geometry, scale=(1, 1, 1), rotate_z=0.0, rotate_x=0.0, translate=(0, 0, 0)):
    """Scale, then rotate around Z, then around X, then move. Normals get
    the inverse scale so they stay perpendicular to the surface."""
    positions, normals, indices = geometry
    cz, sz = math.cos(rotate_z), math.sin(rotate_z)
    cx, sx = math.cos(rotate_x), math.sin(rotate_x)

    def rotate(x, y, z):
        x, y = x * cz - y * sz, x * sz + y * cz
        y, z = y * cx - z * sx, y * sx + z * cx
        return x, y, z

    moved = []
    for x, y, z in positions:
        x, y, z = rotate(x * scale[0], y * scale[1], z * scale[2])
        moved.append((x + translate[0], y + translate[1], z + translate[2]))
    turned = []
    for x, y, z in normals:
        x, y, z = rotate(x / scale[0], y / scale[1], z / scale[2])
        length = math.sqrt(x * x + y * y + z * z)
        turned.append((x / length, y / length, z / length))
    return moved, turned, indices


def paint(geometry, color_at):
    """Adds per-vertex colors: color_at(position, normal) -> linear RGB."""
    positions, normals, indices = geometry
    colors = [color_at(p, n) for p, n in zip(positions, normals)]
    return positions, normals, indices, colors


def limb(length, radius):
    """A capsule hanging from the origin down -Y: a frustum with round ends."""
    return merge(
        frustum(-length + radius, radius, -radius, radius * 1.05),
        sphere((0, -radius, 0), (radius * 1.05,) * 3, 6, 12),
        sphere((0, -length + radius, 0), (radius,) * 3, 6, 12),
    )


def near(point, center, radius, wobble=0.0):
    """True inside a slightly irregular blob, for painting patches."""
    dx, dy, dz = (point[i] - center[i] for i in range(3))
    distance = math.sqrt(dx * dx + dy * dy + dz * dz)
    edge = radius * (1 + wobble * math.sin(dx * 40) * math.sin(dy * 37 + dz * 23))
    return distance < edge


# The head, relative to the neck. Everything on the face sits on HEAD's
# surface, so `on_head` places features at the right depth.
HEAD_CENTER = (0.0, 0.3, 0.0)
HEAD_RADII = (0.4, 0.34, 0.34)
LEFT_EYE = (0.15, 0.33)  # the character's left is +X in glTF


def on_head(x, y, lift=0.0):
    rx, ry, rz = HEAD_RADII
    u, v = x / rx, (y - HEAD_CENTER[1]) / ry
    return (x, y, HEAD_CENTER[2] + rz * math.sqrt(max(0.0, 1 - u * u - v * v)) + lift)


def head_color(point, normal):
    if near(point, (-0.12, 0.6, -0.12), 0.17, 0.2):
        return PATCH
    return FUR


def body_color(point, normal):
    if point[2] > 0.07 and near(point, (0.0, 0.38, 0.17), 0.15, 0.1):
        return LIGHT_PINK
    if near(point, (0.08, 0.5, -0.15), 0.13, 0.2):
        return PATCH
    return FUR


def rounded_ear(height, radius_bottom, radius_tip, segments):
    """A soft triangle: a short cone whose tip is a ball, so the ear
    has a round top instead of a point."""
    tip_y = height - radius_tip
    return merge(
        frustum(0.0, radius_bottom, tip_y, radius_tip, segments),
        sphere((0.0, tip_y, 0.0), (radius_tip,) * 3, 6, segments),
    )


def ear(side):
    """A rounded ear tilted outward; the left ear is pink, the right black."""
    tilt = -0.42 * side
    position = (0.24 * side, 0.52, -0.02)
    outer = transform(
        rounded_ear(0.19, 0.12, 0.05, 16), scale=(1, 1, 0.7), rotate_z=tilt, translate=position,
    )
    inner = transform(
        rounded_ear(0.13, 0.075, 0.032, 12), scale=(1, 1, 0.35), rotate_z=tilt,
        translate=(position[0] - 0.005 * side, position[1] + 0.01, position[2] + 0.04),
    )
    color = PATCH if side > 0 else FUR
    return paint(outer, lambda p, n: color), inner


def smile():
    """A small cat "w": two arcs of tiny beads under the nose."""
    beads = []
    for side in (-1, 1):
        for step in range(7):
            t = step / 6
            x = side * 0.055 * t
            y = 0.19 - 0.022 * math.sin(math.pi * t)
            mx, my = x / 0.17, (y - 0.2) / 0.11
            z = 0.24 + 0.11 * math.sqrt(max(0.0, 1 - mx * mx - my * my)) + 0.002
            beads.append(sphere((x, y, z), (0.011, 0.011, 0.008), 3, 6))
    return merge(*beads)


def eye(x, y):
    """A big dark eye with a shine, set in a light pink ring so it shows up
    against the black fur."""
    center = on_head(x, y, -0.02)
    ring = sphere((center[0], center[1], center[2] - 0.006), (0.08, 0.096, 0.035), 8, 14)
    pupil = sphere(center, (0.062, 0.078, 0.035), 8, 14)
    shine = sphere((x + 0.022, y + 0.03, center[2] + 0.03), (0.022, 0.022, 0.01), 4, 8)
    return ring, pupil, shine


def on_head_toward(direction):
    """The point where a ray from the head's center along `direction`
    meets the head's surface, and the surface normal there."""
    rx, ry, rz = HEAD_RADII
    dx, dy, dz = direction
    t = 1 / math.sqrt((dx / rx) ** 2 + (dy / ry) ** 2 + (dz / rz) ** 2)
    x, y, z = dx * t, dy * t, dz * t
    # The normal of an ellipsoid is its gradient: (x/rx^2, y/ry^2, z/rz^2).
    nx, ny, nz = x / rx**2, y / ry**2, z / rz**2
    length = math.sqrt(nx * nx + ny * ny + nz * nz)
    point = (HEAD_CENTER[0] + x, HEAD_CENTER[1] + y, HEAD_CENTER[2] + z)
    return point, (nx / length, ny / length, nz / length)


def flower_crown():
    """A band of flowers across the top of the head, in front of the ears,
    alternating pink and white."""
    petals = {"petal_pink": [], "petal_white": []}
    centers = []
    count = 7
    for index in range(count):
        angle = math.pi * (-0.42 + 0.84 * index / (count - 1))
        point, normal = on_head_toward((math.sin(angle) * 0.6, 0.75, math.cos(angle) * 0.6))
        # Two directions across the flower's face.
        side = (normal[2], 0.0, -normal[0])
        s_length = math.sqrt(side[0] ** 2 + side[2] ** 2) or 1.0
        side = (side[0] / s_length, 0.0, side[2] / s_length)
        up = (
            normal[1] * side[2] - normal[2] * side[1],
            normal[2] * side[0] - normal[0] * side[2],
            normal[0] * side[1] - normal[1] * side[0],
        )
        color = "petal_pink" if index % 2 == 0 else "petal_white"
        for petal in range(5):
            a = 2 * math.pi * petal / 5
            offset = [0.042 * (math.cos(a) * side[i] + math.sin(a) * up[i]) for i in range(3)]
            spot = tuple(point[i] + offset[i] + normal[i] * 0.012 for i in range(3))
            petals[color].append(sphere(spot, (0.03, 0.03, 0.03), 4, 8))
        centers.append(sphere(tuple(point[i] + normal[i] * 0.03 for i in range(3)), (0.024,) * 3, 4, 8))
    return [(name, merge(*parts)) for name, parts in petals.items()] + [("flower_center", merge(*centers))]


def tail():
    """Beads along an S-curve from the lower back, curling at the tip."""
    beads = []
    count = 14
    for index in range(count):
        t = index / (count - 1)
        # Out behind her, up, and curling to her left at the tip.
        y = 0.34 * t + 0.05 * math.sin(math.pi * t * 2)
        z = -0.3 * math.sin(math.pi * 0.7 * t) - 0.02
        x = 0.13 * math.sin(math.pi * 1.3 * t)
        radius = 0.06 - 0.02 * t
        beads.append(sphere((x, y, z), (radius,) * 3, 5, 8))
    tip_start = 0.24
    return paint(merge(*beads), lambda p, n: LIGHT_PINK if p[1] > tip_start else FUR)


def paw_limb(length, radius, paw_radii, paw_offset_z):
    return limb(length, radius), sphere((0.0, -length + radius * 0.5, paw_offset_z), paw_radii, 6, 12)


LEG = paw_limb(0.26, 0.075, (0.085, 0.055, 0.1), 0.03)
ARM = paw_limb(0.22, 0.06, (0.07, 0.065, 0.07), 0.0)


def arm(side):
    """Arms angle out from the body a little."""
    fur, paw = ARM
    tilt = 0.35 * side
    return [
        ("painted", paint(transform(fur, rotate_z=tilt), lambda p, n: FUR)),
        ("light_pink", transform(paw, rotate_z=tilt)),
    ]


EYES = [eye(LEFT_EYE[0], LEFT_EYE[1]), eye(-LEFT_EYE[0], LEFT_EYE[1])]
LEFT_EAR, RIGHT_EAR = ear(1), ear(-1)

# Every part: name, translation of its origin, and (material, geometry) pairs.
PARTS = [
    ("body", (0.0, 0.0, 0.0), [
        ("painted", paint(sphere((0.0, 0.42, 0.0), (0.21, 0.25, 0.19), 12, 20), body_color)),
    ]),
    ("head", (0.0, 0.62, 0.0), [
        ("painted", paint(sphere(HEAD_CENTER, HEAD_RADII, 16, 28), head_color)),
        ("light_pink", sphere((0.0, 0.2, 0.24), (0.17, 0.11, 0.11), 8, 16)),
        ("pink", sphere((0.0, 0.255, 0.345), (0.038, 0.026, 0.022), 5, 10)),
        ("mouth", smile()),
        ("eye_ring", merge(EYES[0][0], EYES[1][0])),
        ("eye", merge(EYES[0][1], EYES[1][1])),
        ("shine", merge(EYES[0][2], EYES[1][2])),
        ("painted", LEFT_EAR[0]),
        ("painted", RIGHT_EAR[0]),
        ("pink", merge(LEFT_EAR[1], RIGHT_EAR[1])),
        *flower_crown(),
    ]),
    ("leg_left", (0.1, 0.28, 0.0), [
        ("painted", paint(LEG[0], lambda p, n: FUR)),
        ("light_pink", LEG[1]),
    ]),
    ("leg_right", (-0.1, 0.28, 0.0), [
        ("painted", paint(LEG[0], lambda p, n: FUR)),
        ("light_pink", LEG[1]),
    ]),
    ("arm_left", (0.17, 0.56, 0.0), arm(1)),
    ("arm_right", (-0.17, 0.56, 0.0), arm(-1)),
    ("tail", (0.0, 0.3, -0.16), [
        ("painted", tail()),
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
        for material, geometry in pieces:
            positions, normals, indices = geometry[:3]
            colors = geometry[3] if len(geometry) > 3 else None
            assert (colors is not None) == (material == "painted"), f"{name}: paint exactly the painted parts"
            assert len(indices) < 5000, f"{name}: macroquad draws at most 4999 indices per call"
            assert max(indices) < 65536
            position_view = add_view(b"".join(struct.pack("<3f", *p) for p in positions), 34962)
            normal_view = add_view(b"".join(struct.pack("<3f", *n) for n in normals), 34962)
            index_view = add_view(struct.pack(f"<{len(indices)}H", *indices), 34963)
            # Bounds as the float32 values actually stored, as the spec requires.
            stored = [struct.unpack("<3f", struct.pack("<3f", *p)) for p in positions]
            minimum = [min(p[axis] for p in stored) for axis in range(3)]
            maximum = [max(p[axis] for p in stored) for axis in range(3)]
            attributes = {
                "POSITION": add_accessor(position_view, 5126, len(positions), "VEC3", minimum, maximum),
                "NORMAL": add_accessor(normal_view, 5126, len(normals), "VEC3"),
            }
            if colors is not None:
                color_view = add_view(b"".join(struct.pack("<3f", *c) for c in colors), 34962)
                attributes["COLOR_0"] = add_accessor(color_view, 5126, len(colors), "VEC3")
            primitives.append({
                "attributes": attributes,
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
