#!/usr/bin/env python3
"""Builds assets/character.gltf (+ character.bin): the player model, a
black kitten with pink markings and a flower crown (an original design).

Standard library only, so anyone can regenerate it. The output is
byte-for-byte reproducible: `./scripts/check.sh` regenerates it and fails
if the committed files differ.

Each body part is one smooth surface: simple shapes (ellipsoids, rounded
cones) melted together with a smooth union, then meshed (see sdf_mesh.py).
So a paw grows out of its arm and the ears out of the head, with no seams.
Color regions are cut into the mesh with crisp borders. Only small details
(eyes, nose, mouth, flowers) are separate pieces on top.

The model is glTF 2.0: meters, +Y up, the character faces +Z. Its parts'
origins sit at the joints, so the game can swing a limb by rotating its
part around its own origin:

    character
      body        torso, origin at the feet
      head        origin at the neck: head, muzzle, ears, face, flowers
      leg_left    origin at the hip, the limb hangs down -Y
      leg_right
      arm_left    origin at the shoulder
      arm_right
      tail        origin at the base of the tail

Usage:
    python3 tools/make_character.py          # write the assets
    python3 tools/make_character.py --check  # exit 1 if they are stale
"""

import json
import math
import struct
import sys
from pathlib import Path

from sdf_mesh import (
    add, ellipsoid, mesh, normalize, paint, plane_below, raycast, round_cone,
    scale, smooth_union, squash, tilted,
)

ROOT = Path(__file__).resolve().parent.parent
GLTF_PATH = ROOT / "assets" / "character.gltf"
BIN_PATH = ROOT / "assets" / "character.bin"

# Colors are linear RGB, as glTF expects. "painted" is white: those
# primitives carry per-vertex colors (COLOR_0).
MATERIALS = {
    "painted": [1.0, 1.0, 1.0],
    "nose": [0.92, 0.22, 0.42],
    "shine": [1.0, 1.0, 1.0],
    "mouth": [0.20, 0.06, 0.06],
    "petal_pink": [1.00, 0.55, 0.70],
    "petal_white": [1.00, 0.96, 0.94],
    "flower_center": [1.00, 0.75, 0.10],
}
# Black fur, kept a touch above pure black so the lighting shows her shape.
FUR = (0.035, 0.03, 0.045)
# Her markings (left ear, top of the head): a rosy pink.
PATCH = (0.95, 0.30, 0.50)
# Muzzle, belly, inner ears, paws, tail tip.
LIGHT_PINK = (1.00, 0.62, 0.72)
# Around the eyes, so they show up against the black fur.
EYE_RING = (1.00, 0.80, 0.86)
PUPIL = (0.02, 0.015, 0.03)

# Mesh resolution: the edge length of the sampling grid, in meters. Thin
# parts need a finer grid to stay round.
STEP_LARGE = 0.04
STEP_SMALL = 0.025

# macroquad draws at most 4999 indices per call; bigger meshes are split.
INDICES_PER_PRIMITIVE_MAX = 4998


def sphere(center, radii, rings=10, segments=16):
    """A small UV ellipsoid, for details that sit on top of the surface."""
    cx, cy, cz = center
    rx, ry, rz = radii
    positions, normals, indices = [], [], []
    for ring in range(rings + 1):
        polar = math.pi * ring / rings
        for segment in range(segments + 1):
            azimuth = 2 * math.pi * segment / segments
            nx = math.sin(polar) * math.sin(azimuth)
            ny = math.cos(polar)
            nz = math.sin(polar) * math.cos(azimuth)
            positions.append((cx + nx * rx, cy + ny * ry, cz + nz * rz))
            gx, gy, gz = nx / rx, ny / ry, nz / rz
            norm = math.sqrt(gx * gx + gy * gy + gz * gz)
            normals.append((gx / norm, gy / norm, gz / norm))
    stride = segments + 1
    for ring in range(rings):
        for segment in range(segments):
            a = ring * stride + segment
            b = a + stride
            indices += [a, b, a + 1, a + 1, b, b + 1]
    return positions, normals, indices


def merge(*geometries):
    positions, normals, indices = [], [], []
    for p, n, i in geometries:
        offset = len(positions)
        positions += p
        normals += n
        indices += [index + offset for index in i]
    return positions, normals, indices


# ------------------------------------------------------------------- head
# Relative to the neck.

HEAD_CENTER = (0.0, 0.3, 0.0)
MUZZLE = ellipsoid((0.0, 0.2, 0.24), (0.17, 0.11, 0.11))
EYES = [(0.15, 0.33), (-0.15, 0.33)]  # the character's left is +X in glTF


def ear_shape(side, shrink=0.0, forward=0.0):
    """A soft triangle tilted outward: a rounded cone, flattened front to back."""
    base = (0.24 * side, 0.5, -0.02 + forward)
    cone = round_cone(base, (base[0], base[1] + 0.15, base[2]), 0.12 - shrink, 0.05 - shrink * 0.5)
    return tilted(squash(cone, 1.0, 1.0, 0.7), -0.42 * side, base)


HEAD = smooth_union(
    0.05,
    smooth_union(0.06, ellipsoid(HEAD_CENTER, (0.4, 0.34, 0.34)), MUZZLE),
    ear_shape(1),
    ear_shape(-1),
)


PUPIL_RADII = (0.062, 0.078)
# The ring around each eye, a little bigger than the pupil, same proportions.
EYE_RING_RADII = (0.084, 0.104)


def face_ellipse(x, y, radii):
    """An ellipse on the face as seen from the front, projected straight
    back onto the head. Measured in the face's plane rather than in 3D, so
    a pupil and its ring stay concentric even where the head curves away
    toward the sides (3D shapes there shift, and her eyes looked crossed)."""
    rx, ry = radii

    def field(p):
        if p[2] < 0.1:
            return 1.0
        dx, dy = (p[0] - x) / rx, (p[1] - y) / ry
        return (math.sqrt(dx * dx + dy * dy) - 1.0) * min(rx, ry)

    return field


def head_part():
    surface = mesh(HEAD, (-0.5, -0.1, -0.42), (0.5, 0.82, 0.45), STEP_LARGE)
    regions = [
        *[(face_ellipse(x, y, PUPIL_RADII), PUPIL) for x, y in EYES],
        *[(face_ellipse(x, y, EYE_RING_RADII), EYE_RING) for x, y in EYES],
        # Inner ears: a smaller ear shape pushed forward shows only in front.
        (ear_shape(1, shrink=0.045, forward=0.05), LIGHT_PINK),
        (ear_shape(-1, shrink=0.045, forward=0.05), LIGHT_PINK),
        (lambda p: MUZZLE(p) - 0.012, LIGHT_PINK),
        (lambda p: ear_shape(1)(p) - 0.015 if p[1] > 0.47 else 1.0, PATCH),
        (ellipsoid((-0.12, 0.6, -0.14), (0.17, 0.12, 0.17)), PATCH),
    ]
    pieces = [("painted", paint(HEAD, surface, regions, FUR))]
    pieces += face_details()
    pieces += flower_crown()
    return pieces


def on_face(x, y):
    """The point of the head's surface straight in front of (x, y)."""
    return raycast(HEAD, (x, y, 0.8), (0.0, 0.0, -1.0))


def face_details():
    shines = []
    for x, y in EYES:
        spot = on_face(x + 0.022, y + 0.03)
        shines.append(sphere((spot[0], spot[1], spot[2] + 0.004), (0.022, 0.022, 0.01), 4, 8))
    nose = on_face(0.0, 0.255)
    beads = []
    for side in (-1, 1):
        for step in range(7):
            t = step / 6
            x = side * 0.055 * t
            y = 0.185 - 0.022 * math.sin(math.pi * t)
            beads.append(sphere(on_face(x, y), (0.011, 0.011, 0.008), 3, 5))
    return [
        ("shine", merge(*shines)),
        ("nose", sphere((0.0, nose[1], nose[2]), (0.038, 0.026, 0.022), 5, 10)),
        ("mouth", merge(*beads)),
    ]


def flower_crown():
    """A band of flowers across the top of the head, in front of the ears,
    alternating pink and white."""
    petals = {"petal_pink": [], "petal_white": []}
    centers = []
    count = 7
    for index in range(count):
        angle = math.pi * (-0.42 + 0.84 * index / (count - 1))
        direction = (math.sin(angle) * 0.6, 0.75, math.cos(angle) * 0.6)
        point = raycast(HEAD, add(HEAD_CENTER, scale(normalize(direction), 0.9)), scale(direction, -1.0))
        normal = normalize(sub3(point, HEAD_CENTER))
        side = normalize((normal[2], 0.0, -normal[0]))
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


def sub3(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


# ------------------------------------------------------------------- body
# Relative to the feet.

BODY = ellipsoid((0.0, 0.42, 0.0), (0.21, 0.25, 0.19))


def body_part():
    surface = mesh(BODY, (-0.26, 0.12, -0.24), (0.26, 0.72, 0.24), STEP_LARGE * 0.9)
    regions = [
        (ellipsoid((0.0, 0.38, 0.2), (0.14, 0.17, 0.12)), LIGHT_PINK),
    ]
    return [("painted", paint(BODY, surface, regions, FUR))]


# ------------------------------------------------------------------ limbs
# Relative to the joint; limbs hang down -Y.

LEG = smooth_union(
    0.06,
    round_cone((0.0, 0.0, 0.0), (0.0, -0.19, 0.0), 0.075, 0.068),
    ellipsoid((0.0, -0.23, 0.035), (0.085, 0.06, 0.105)),
)


def leg_part():
    surface = mesh(LEG, (-0.12, -0.32, -0.12), (0.12, 0.1, 0.18), STEP_SMALL)
    return [("painted", paint(LEG, surface, [(plane_below(-0.17), LIGHT_PINK)], FUR))]


def arm_shape(side):
    """A tapered arm melting into a round paw, angled out from the body."""
    straight = smooth_union(
        0.05,
        round_cone((0.0, 0.0, 0.0), (0.0, -0.16, 0.0), 0.065, 0.052),
        ellipsoid((0.0, -0.2, 0.0), (0.07, 0.065, 0.07)),
    )
    return tilted(straight, 0.35 * side, (0.0, 0.0, 0.0))


def arm_part(side):
    shape = arm_shape(side)
    surface = mesh(shape, (-0.2, -0.32, -0.12), (0.2, 0.1, 0.12), STEP_SMALL)
    # The paw's border is a straight cuff across the wrist.
    c, s = math.cos(-0.35 * side), math.sin(-0.35 * side)
    cuff = lambda p: (p[0] * s + p[1] * c) + 0.15  # noqa: E731
    return [("painted", paint(shape, surface, [(cuff, LIGHT_PINK)], FUR))]


# ------------------------------------------------------------------- tail
# Relative to the base of the tail.


def tail_points(count=12):
    """Out behind her, up, and curling to her left at the tip."""
    points = []
    for index in range(count):
        t = index / (count - 1)
        y = 0.34 * t + 0.05 * math.sin(math.pi * t * 2)
        z = -0.3 * math.sin(math.pi * 0.7 * t) - 0.02
        x = 0.13 * math.sin(math.pi * 1.3 * t)
        points.append(((x, y, z), 0.058 - 0.02 * t))
    return points


def tail_shape():
    points = tail_points()
    segments = [round_cone(a, b, ra, rb) for (a, ra), (b, rb) in zip(points, points[1:])]
    return lambda p: min(segment(p) for segment in segments)


TAIL = tail_shape()


def tail_part():
    surface = mesh(TAIL, (-0.2, -0.1, -0.42), (0.25, 0.5, 0.1), STEP_SMALL)
    tip = tail_points()[-1][0]
    regions = [(ellipsoid(tip, (0.09, 0.09, 0.09)), LIGHT_PINK)]
    return [("painted", paint(TAIL, surface, regions, FUR))]


# Every part: name, translation of its origin, and (material, geometry) pairs.
def parts():
    leg = leg_part()
    return [
        ("body", (0.0, 0.0, 0.0), body_part()),
        ("head", (0.0, 0.62, 0.0), head_part()),
        ("leg_left", (0.1, 0.28, 0.0), leg),
        ("leg_right", (-0.1, 0.28, 0.0), leg),
        ("arm_left", (0.17, 0.56, 0.0), arm_part(1)),
        ("arm_right", (-0.17, 0.56, 0.0), arm_part(-1)),
        ("tail", (0.0, 0.3, -0.16), tail_part()),
    ]


def split(geometry):
    """Splits a mesh into pieces small enough for one draw call each."""
    positions, normals, indices = geometry[:3]
    colors = geometry[3] if len(geometry) > 3 else None
    if len(indices) <= INDICES_PER_PRIMITIVE_MAX:
        return [geometry]
    pieces = []
    for start in range(0, len(indices), INDICES_PER_PRIMITIVE_MAX):
        chunk = indices[start:start + INDICES_PER_PRIMITIVE_MAX]
        remap = {}
        for index in chunk:
            remap.setdefault(index, len(remap))
        order = sorted(remap, key=remap.get)
        piece = (
            [positions[i] for i in order],
            [normals[i] for i in order],
            [remap[i] for i in chunk],
        )
        pieces.append(piece + (([colors[i] for i in order],) if colors else ()))
    return pieces


def build():
    material_names = list(MATERIALS)
    document = {
        "asset": {"version": "2.0", "generator": "babygame tools/make_character.py"},
        "scene": 0,
        "scenes": [{"name": "character", "nodes": [0]}],
        "nodes": [{"name": "character", "children": list(range(1, 8))}],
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

    for name, translation, pieces in parts():
        primitives = []
        for material, geometry in [(m, piece) for m, g in pieces for piece in split(g)]:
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
                # Normalized bytes (RGBA, as vertex data must be 4-byte aligned):
                # a quarter of the size of floats, and plenty for flat colors.
                rgba = b"".join(struct.pack("<4B", *(round(v * 255) for v in c), 255) for c in colors)
                color_view = add_view(rgba, 34962)
                attributes["COLOR_0"] = add_accessor(color_view, 5121, len(colors), "VEC4")
                document["accessors"][attributes["COLOR_0"]]["normalized"] = True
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
