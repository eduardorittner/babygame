"""Smooth meshes from signed distance functions (SDFs), standard library only.

An SDF maps a point to its signed distance from a surface: negative inside,
positive outside. Shapes are built by combining simple SDFs (ellipsoids,
rounded cones) with a *smooth* union, which melts them together with a
soft fillet instead of leaving a visible seam where they meet.

`mesh()` turns an SDF into triangles (surface nets), snaps the vertices
onto the true surface, and takes normals from the SDF's gradient, so the
shading is smooth even at low resolution.

`paint()` gives the mesh crisp color regions: every triangle that crosses
a region's border is cut along it, so two colors meet in a clean line
instead of blending across a whole triangle.

The output is the same bytes on every machine, which `./scripts/check.sh`
verifies on CI's Linux. So the math here uses only + - * / and sqrt,
which IEEE 754 rounds exactly the same everywhere. `math.sin`, `math.cos`
and `**` come from each platform's math library and can differ in the
last bit, enough to move a vertex: use `sin`, `cos` and `x * x` from this
module instead. Don't `sum()` floats either: since Python 3.12 it uses
compensated summation, so results differ between Python versions.
"""

import math

# ------------------------------------------------------ portable math

TAYLOR_TERMS = 24


def sin(x):
    """sin with only + - * /: the same result on every platform."""
    turns = round(x / (2 * math.pi))
    x = x - turns * (2 * math.pi)
    term, total = x, x
    for n in range(1, TAYLOR_TERMS):
        term = -term * x * x / ((2 * n) * (2 * n + 1))
        total += term
    return total


def cos(x):
    return sin(x + math.pi / 2)


def square(x):
    return x * x


# ---------------------------------------------------------------- vectors


def add(a, b):
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def sub(a, b):
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def scale(a, s):
    return (a[0] * s, a[1] * s, a[2] * s)


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def length(a):
    return math.sqrt(dot(a, a))


def normalize(a):
    return scale(a, 1.0 / length(a))


def rotate_z(p, cos_angle, sin_angle):
    return (p[0] * cos_angle - p[1] * sin_angle, p[0] * sin_angle + p[1] * cos_angle, p[2])


# ------------------------------------------------------------- primitives


def ellipsoid(center, radii):
    """Approximate distance to an ellipsoid (exact sign, smooth field)."""
    rx, ry, rz = radii

    def sdf(p):
        x, y, z = p[0] - center[0], p[1] - center[1], p[2] - center[2]
        k0 = math.sqrt(square(x / rx) + square(y / ry) + square(z / rz))
        k1 = math.sqrt(square(x / (rx * rx)) + square(y / (ry * ry)) + square(z / (rz * rz)))
        if k1 == 0.0:
            return -min(radii)
        return k0 * (k0 - 1.0) / k1

    return sdf


def round_cone(a, b, radius_a, radius_b):
    """A capsule whose two ends have different radii, from a to b."""
    ba = sub(b, a)
    l2 = dot(ba, ba)
    rr = radius_a - radius_b
    a2 = l2 - rr * rr
    il2 = 1.0 / l2

    def sdf(p):
        pa = sub(p, a)
        y = dot(pa, ba)
        z = y - l2
        xv = sub(scale(pa, l2), scale(ba, y))
        x2 = dot(xv, xv)
        y2 = y * y * l2
        z2 = z * z * l2
        k = (1.0 if rr > 0 else -1.0 if rr < 0 else 0.0) * rr * rr * x2
        if (1.0 if z > 0 else -1.0) * a2 * z2 > k:
            return math.sqrt(x2 + z2) * il2 - radius_b
        if (1.0 if y > 0 else -1.0) * a2 * y2 < k:
            return math.sqrt(x2 + y2) * il2 - radius_a
        return (math.sqrt(x2 * a2 * il2) + y * rr) * il2 - radius_a

    return sdf


def smooth_union(k, *sdfs):
    """Union with a rounded fillet of about `k` meters where shapes meet."""

    def sdf(p):
        result = sdfs[0](p)
        for other in sdfs[1:]:
            d = other(p)
            h = max(k - abs(result - d), 0.0) / k
            result = min(result, d) - h * h * k * 0.25
        return result

    return sdf


def squash(sdf, sx, sy, sz):
    """Scales a shape by (sx, sy, sz). The field is then only approximately
    a distance, which is fine for meshing and painting."""
    smallest = min(sx, sy, sz)
    return lambda p: sdf((p[0] / sx, p[1] / sy, p[2] / sz)) * smallest


def tilted(sdf, angle, pivot):
    """Rotates a shape by `angle` radians around the Z axis through `pivot`."""
    c, s = cos(-angle), sin(-angle)
    return lambda p: sdf(add(rotate_z(sub(p, pivot), c, s), pivot))


def plane_below(height):
    """A region: everything below y = height."""
    return lambda p: p[1] - height


# ---------------------------------------------------------------- meshing

GRADIENT_STEP = 1e-4
PROJECTION_STEPS = 3


def gradient(sdf, p):
    e = GRADIENT_STEP
    return (
        sdf((p[0] + e, p[1], p[2])) - sdf((p[0] - e, p[1], p[2])),
        sdf((p[0], p[1] + e, p[2])) - sdf((p[0], p[1] - e, p[2])),
        sdf((p[0], p[1], p[2] + e)) - sdf((p[0], p[1], p[2] - e)),
    )


def project(sdf, p):
    """Moves p onto the surface (a few Newton steps along the gradient)."""
    for _ in range(PROJECTION_STEPS):
        g = gradient(sdf, p)
        g2 = dot(g, g)
        if g2 == 0.0:
            break
        # The finite difference spans 2e, so the slope is g / (2e).
        p = sub(p, scale(g, sdf(p) * 2 * GRADIENT_STEP / g2))
    return p


def mesh(sdf, bounds_min, bounds_max, step):
    """Surface nets: one vertex per grid cell that the surface crosses, one
    quad per grid edge that it crosses. Returns a list of triangles, each a
    tuple of three points on the surface, wound counter-clockwise when seen
    from outside."""
    counts = [int(math.ceil((bounds_max[i] - bounds_min[i]) / step)) + 1 for i in range(3)]
    nx, ny, nz = counts

    def point(i, j, k):
        return (bounds_min[0] + i * step, bounds_min[1] + j * step, bounds_min[2] + k * step)

    values = {}
    for i in range(nx):
        for j in range(ny):
            for k in range(nz):
                values[(i, j, k)] = sdf(point(i, j, k))
    for key, value in values.items():
        edge = key[0] in (0, nx - 1) or key[1] in (0, ny - 1) or key[2] in (0, nz - 1)
        assert not (edge and value < 0), "the shape touches the edge of its bounds"

    corners = [(a, b, c) for a in (0, 1) for b in (0, 1) for c in (0, 1)]
    cell_edges = [(u, v) for u in range(8) for v in range(u + 1, 8)
                  if sum(abs(corners[u][d] - corners[v][d]) for d in range(3)) == 1]
    vertices = {}
    for i in range(nx - 1):
        for j in range(ny - 1):
            for k in range(nz - 1):
                cell = [(i + a, j + b, k + c) for a, b, c in corners]
                signs = [values[c] < 0 for c in cell]
                if all(signs) or not any(signs):
                    continue
                crossings = []
                for u, v in cell_edges:
                    if signs[u] != signs[v]:
                        fu, fv = values[cell[u]], values[cell[v]]
                        t = fu / (fu - fv)
                        crossings.append(add(point(*cell[u]), scale(sub(point(*cell[v]), point(*cell[u])), t)))
                total = (0.0, 0.0, 0.0)
                for c in crossings:
                    total = add(total, c)
                center = scale(total, 1.0 / len(crossings))
                vertices[(i, j, k)] = project(sdf, center)

    triangles = []
    for (i, j, k), value in values.items():
        for axis in range(3):
            other = [i, j, k]
            other[axis] += 1
            other = tuple(other)
            if other not in values or (value < 0) == (values[other] < 0):
                continue
            a1, a2 = [d for d in range(3) if d != axis]
            quad = []
            for d1, d2 in ((0, 0), (1, 0), (1, 1), (0, 1)):
                cell = [i, j, k]
                cell[a1] -= d1
                cell[a2] -= d2
                quad.append(vertices.get(tuple(cell)))
            if None in quad:
                continue
            for triangle in ((quad[0], quad[1], quad[2]), (quad[0], quad[2], quad[3])):
                triangles.append(orient(sdf, triangle))
    return triangles


def orient(sdf, triangle):
    """Winds the triangle so its face normal points out of the shape."""
    a, b, c = triangle
    n = cross(sub(b, a), sub(c, a))
    centroid = scale(add(add(a, b), c), 1.0 / 3.0)
    return triangle if dot(n, gradient(sdf, centroid)) >= 0 else (a, c, b)


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


# --------------------------------------------------------------- painting


def refine(sdf, triangles, regions, levels):
    """Splits the triangles along color borders into smaller ones, so the
    borders are smooth curves without spending detail everywhere else.

    Each level halves every edge that a border crosses.
    Neighbors are split along the same edges (one, two or three of them per
    triangle), so the mesh stays watertight: no cracks or T-junctions."""
    for _ in range(levels):
        midpoints = {}

        def near_border(p, q):
            # Only edges a border crosses: a field can stay near zero over
            # a whole area (the muzzle is part of the head's surface), so
            # "close to zero" would refine much more than the border.
            return any((region(p) < 0) != (region(q) < 0) for region, _ in regions)

        def midpoint(p, q):
            key = (p, q) if p < q else (q, p)
            if key not in midpoints:
                midpoints[key] = project(sdf, scale(add(key[0], key[1]), 0.5)) if near_border(*key) else None
            return midpoints[key]

        result = []
        for a, b, c in triangles:
            ab, bc, ca = midpoint(a, b), midpoint(b, c), midpoint(c, a)
            split = (ab is not None) + (bc is not None) + (ca is not None)
            if split == 0:
                result.append((a, b, c))
            elif split == 3:
                result += [(a, ab, ca), (ab, b, bc), (ca, bc, c), (ab, bc, ca)]
            else:
                # Rotate so the pattern starts at a fixed corner, keeping winding.
                corners, mids = [a, b, c], [ab, bc, ca]
                for shift in range(3):
                    v = corners[shift:] + corners[:shift]
                    m = mids[shift:] + mids[:shift]
                    if split == 1 and m[0] is not None:
                        result += [(v[0], m[0], v[2]), (m[0], v[1], v[2])]
                        break
                    if split == 2 and m[0] is not None and m[1] is not None:
                        result += [(v[0], m[0], v[2]), (m[0], v[1], m[1]), (m[0], m[1], v[2])]
                        break
        triangles = result
    return triangles


BISECTION_STEPS = 24


def border_point(sdf, region, p, q):
    """The point on the surface between p and q (fp < 0 <= fq or the other
    way) where the region's field is exactly zero, found by bisection, so
    every border vertex lies on the true border curve."""
    inside, outside = (p, q) if region(p) < 0 else (q, p)
    for _ in range(BISECTION_STEPS):
        middle = project(sdf, scale(add(inside, outside), 0.5))
        if region(middle) < 0:
            inside = middle
        else:
            outside = middle
    return project(sdf, scale(add(inside, outside), 0.5))


def cut(sdf, triangles, region):
    """Cuts every triangle that crosses the border of `region` (a field,
    negative inside) along that border, keeping the pieces on the surface."""
    crossings = {}

    def crossing(p, q):
        # Same endpoints in the same order give the same point, so the two
        # triangles that share an edge are cut at exactly the same place.
        key = (p, q) if p < q else (q, p)
        if key not in crossings:
            crossings[key] = border_point(sdf, region, key[0], key[1])
        return crossings[key]

    result = []
    for triangle in triangles:
        inside = [region(p) < 0 for p in triangle]
        if all(inside) or not any(inside):
            result.append(triangle)
            continue
        # Rotate so the vertex alone on its side comes first, keeping winding.
        for shift in range(3):
            a, b, c = triangle[shift:] + triangle[:shift]
            ia, ib, ic = inside[shift:] + inside[:shift]
            if ib == ic and ia != ib:
                break
        ab, ac = crossing(a, b), crossing(a, c)
        result += [(a, ab, ac), (ab, b, c), (ab, c, ac)]
    return result


# Each level halves the triangles along borders: 3 cm becomes about 1.5 cm.
BORDER_REFINE_LEVELS = 1


def paint(sdf, triangles, regions, base_color):
    """Colors the surface: the first region (field, color) whose field is
    negative at a triangle's center colors it, else `base_color`. Returns
    (positions, normals, indices, colors) with shared vertices merged."""
    triangles = refine(sdf, triangles, regions, BORDER_REFINE_LEVELS)
    for region, _ in regions:
        triangles = cut(sdf, triangles, region)
    positions, normals, colors, indices = [], [], [], []
    index_of = {}
    for triangle in triangles:
        centroid = scale(add(add(triangle[0], triangle[1]), triangle[2]), 1.0 / 3.0)
        color = next((c for region, c in regions if region(centroid) < 0), base_color)
        for p in triangle:
            key = (p, color)
            if key not in index_of:
                index_of[key] = len(positions)
                positions.append(p)
                normals.append(normalize(gradient(sdf, p)))
                colors.append(color)
            indices.append(index_of[key])
    return positions, normals, indices, colors


def raycast(sdf, origin, direction, distance_max=2.0, steps_max=256):
    """The first point where a ray from `origin` meets the surface."""
    direction = normalize(direction)
    travelled = 0.0
    for _ in range(steps_max):
        p = add(origin, scale(direction, travelled))
        d = sdf(p)
        if d < 1e-5:
            return project(sdf, p)
        travelled += d * 0.8
        assert travelled < distance_max, "the ray missed the surface"
    raise AssertionError("the ray did not converge")
