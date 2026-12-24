"""Mesh building helpers for the facade kit (bmesh based, no operators).

Frame: X along the facade, Z up, wall front at Y=0 facing +Y, wall body at Y<0.
Every primitive is created inside a Part. A Part has one material and one UV mode;
when the part closes it is welded, normals are recalculated, edges are optionally
chamfered (segments=1, "chunky" bevel), UVs are projected and an optional rigid
transform is applied. UVs are computed in the part's local frame, so transformed
parts keep undistorted texel density.
"""
import math
from contextlib import contextmanager

import bmesh
from mathutils import Matrix, Vector, noise

AXES = {"x": 0, "y": 1, "z": 2}


class KitContext:
    """Read-only data shared by all builders (params, material tile sizes, trim bands)."""

    def __init__(self, params):
        self.p = params
        tex = params["texel"]
        self.sheet_m = tex["trim_sheet_m"]
        self.pad_m = tex["trim_pad_px"] / tex["px_per_m"]
        self.tile_m = {k: v["tile_m"] for k, v in params["tiling_materials"].items() if not k.startswith("_")}
        self.bands = params["trim_sheet"]["bands"]
        self.trim_mat = params["trim_sheet"]["material"]
        self.weld = params["shading"]["weld_dist"]


class MeshBuilder:
    def __init__(self, name, ctx):
        self.name = name
        self.ctx = ctx
        self.bm = bmesh.new()
        self.uv = self.bm.loops.layers.uv.new("UVMap")
        self.tag = self.bm.faces.layers.int.new("part")
        self.mat_names = []
        self._part_counter = 0

    def mat_index(self, mat):
        if mat not in self.mat_names:
            self.mat_names.append(mat)
        return self.mat_names.index(mat)

    @contextmanager
    def part(self, mat, uv, bevel=0.0, M=None, closed=True, bevel_angle_deg=30.0):
        p = Part(self, mat, uv)
        yield p
        p.finish(bevel=bevel, M=M, closed=closed, bevel_angle_deg=bevel_angle_deg)


class Part:
    def __init__(self, mb, mat, uv):
        self.mb = mb
        self.bm = mb.bm
        self.mat = mat
        self.mi = mb.mat_index(mat)
        self.uv_mode = uv
        self.oriented = False  # set by builders that orient every face explicitly

    # ------------------------------------------------------------------ faces
    def poly(self, pts):
        if len(pts) < 3:
            return None
        verts = [self.bm.verts.new(Vector(p)) for p in pts]
        try:
            f = self.bm.faces.new(verts)
        except ValueError:
            return None
        f.material_index = self.mi
        return f

    def box(self, x0, y0, z0, x1, y1, z1, skip=()):
        x0, x1 = min(x0, x1), max(x0, x1)
        y0, y1 = min(y0, y1), max(y0, y1)
        z0, z1 = min(z0, z1), max(z0, z1)
        v = [(x0, y0, z0), (x1, y0, z0), (x1, y1, z0), (x0, y1, z0),
             (x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)]
        faces = {"-z": (0, 3, 2, 1), "+z": (4, 5, 6, 7), "-y": (0, 1, 5, 4),
                 "+x": (1, 2, 6, 5), "+y": (2, 3, 7, 6), "-x": (3, 0, 4, 7)}
        for key, idx in faces.items():
            if key not in skip:
                self.poly([v[i] for i in idx])

    def prism(self, profile, axis, a0, a1, segs=1, caps=True, end_fn=None):
        """Extrude a closed 2D profile along an axis.

        profile: list of (u, w) points in the plane orthogonal to `axis`
        (axis x -> (y, z), axis y -> (x, z), axis z -> (x, y)).
        end_fn(u, w) -> coordinate along the axis for the a1 end (mitre cuts).
        """
        def to3(a, u, w):
            if axis == "x":
                return (a, u, w)
            if axis == "y":
                return (u, a, w)
            return (u, w, a)

        n = len(profile)
        rings = []
        for s in range(segs + 1):
            t = s / segs
            ring = []
            for (u, w) in profile:
                end = end_fn(u, w) if end_fn else a1
                ring.append(to3(a0 + (end - a0) * t, u, w))
            rings.append(ring)
        for s in range(segs):
            r0, r1 = rings[s], rings[s + 1]
            for i in range(n):
                j = (i + 1) % n
                self.poly([r0[i], r0[j], r1[j], r1[i]])
        if caps:
            self.poly(list(reversed(rings[0])))
            self.poly(list(rings[-1]))

    def lathe(self, profile, sides, center, axis="z", caps=True, phase=0.0):
        """Revolve (radius, height) profile around an axis through center (2 coords)."""
        rings = []
        for (r, h) in profile:
            ring = []
            for k in range(sides):
                a = phase + 2 * math.pi * k / sides
                c, s = r * math.cos(a), r * math.sin(a)
                if axis == "z":
                    ring.append((center[0] + c, center[1] + s, h))
                elif axis == "x":
                    ring.append((h, center[0] + c, center[1] + s))
                else:
                    ring.append((center[0] + c, h, center[1] + s))
            rings.append(ring)
        for i in range(len(rings) - 1):
            for k in range(sides):
                m = (k + 1) % sides
                self.poly([rings[i][k], rings[i][m], rings[i + 1][m], rings[i + 1][k]])
        if caps:
            if profile[0][0] > 1e-6:
                self.poly(list(reversed(rings[0])))
            if profile[-1][0] > 1e-6:
                self.poly(list(rings[-1]))

    def poly_n(self, pts, normal):
        """Polygon whose winding is forced to face `normal` (for parts that skip normal recalculation)."""
        f = self.poly(pts)
        if f is not None:
            f.normal_update()
            if f.normal.dot(Vector(normal)) < 0:
                f.normal_flip()
        return f

    def wall_grid(self, W, H, T, holes=(), xs_extra=(), zs_extra=(), y_front=0.0, arc_segments=8,
                  cap_inset=0.01):
        """Wall slab [0,W]x[y_front-T,y_front]x[0,H] with rectangular / segmental-arch holes.

        hole: dict(x0, x1, z0, z1) or with arch: dict(x0, x1, z0, z1=spring, rise, zt) where the arch
        zone [x0,x1]x[z1,zt] is filled with spandrel polygons. Vertices are shared along all grid
        lines (no T-junctions). The two side end caps are pulled in by cap_inset so that at a bare
        outer corner they never lie in the same plane as the neighbouring wall's face (no z-fighting).
        Face orientation is explicit, so the part must not recalculate normals.
        """
        self.oriented = True
        yf, yb = y_front, y_front - T
        xs = {0.0, W}
        zs = {0.0, H}
        for h in holes:
            xs.update((h["x0"], h["x1"]))
            zs.update((h["z0"], h["z1"]))
            if h.get("rise"):
                zs.add(h["zt"])
        xs.update(x for x in xs_extra if 0 < x < W)
        zs.update(z for z in zs_extra if 0 < z < H)
        xs = sorted(xs)
        zs = sorted(zs)
        FRONT, BACK = (0, 1, 0), (0, -1, 0)

        def blocked(cx, cz):
            for h in holes:
                ztop = h["zt"] if h.get("rise") else h["z1"]
                if h["x0"] < cx < h["x1"] and h["z0"] < cz < ztop:
                    return True
            return False

        def zrange(a, b):
            return [z for z in zs if a - 1e-9 <= z <= b + 1e-9]

        def xrange_(a, b):
            return [x for x in xs if a - 1e-9 <= x <= b + 1e-9]

        for i in range(len(xs) - 1):
            for j in range(len(zs) - 1):
                xa, xb, za, zb = xs[i], xs[i + 1], zs[j], zs[j + 1]
                if blocked((xa + xb) / 2, (za + zb) / 2):
                    continue
                self.poly_n([(xa, yf, za), (xb, yf, za), (xb, yf, zb), (xa, yf, zb)], FRONT)
                self.poly_n([(xa, yb, za), (xb, yb, za), (xb, yb, zb), (xa, yb, zb)], BACK)
        # side caps, inset (separate quads)
        ci = cap_inset
        for j in range(len(zs) - 1):
            za, zb = zs[j], zs[j + 1]
            if not blocked(1e-6, (za + zb) / 2):
                self.poly_n([(ci, yb, za), (ci, yf, za), (ci, yf, zb), (ci, yb, zb)], (-1, 0, 0))
            if not blocked(W - 1e-6, (za + zb) / 2):
                self.poly_n([(W - ci, yb, za), (W - ci, yf, za), (W - ci, yf, zb), (W - ci, yb, zb)], (1, 0, 0))
        for i in range(len(xs) - 1):
            xa, xb = xs[i], xs[i + 1]
            if not blocked((xa + xb) / 2, 1e-6):
                self.poly_n([(xa, yb, 0), (xb, yb, 0), (xb, yf, 0), (xa, yf, 0)], (0, 0, -1))
            if not blocked((xa + xb) / 2, H - 1e-6):
                self.poly_n([(xa, yb, H), (xb, yb, H), (xb, yf, H), (xa, yf, H)], (0, 0, 1))
        # reveals (normals point into the opening)
        for h in holes:
            x0, x1, z0, z1 = h["x0"], h["x1"], h["z0"], h["z1"]
            jz = zrange(z0, z1)
            for k in range(len(jz) - 1):
                self.poly_n([(x0, yf, jz[k]), (x0, yb, jz[k]), (x0, yb, jz[k + 1]), (x0, yf, jz[k + 1])], (1, 0, 0))
                self.poly_n([(x1, yb, jz[k]), (x1, yf, jz[k]), (x1, yf, jz[k + 1]), (x1, yb, jz[k + 1])], (-1, 0, 0))
            hx = xrange_(x0, x1)
            if z0 > 1e-6:
                for k in range(len(hx) - 1):
                    self.poly_n([(hx[k], yf, z0), (hx[k + 1], yf, z0), (hx[k + 1], yb, z0), (hx[k], yb, z0)],
                                (0, 0, 1))
            if not h.get("rise"):
                for k in range(len(hx) - 1):
                    self.poly_n([(hx[k], yb, z1), (hx[k + 1], yb, z1), (hx[k + 1], yf, z1), (hx[k], yf, z1)],
                                (0, 0, -1))
            else:
                arc = segmental_arc(x0, x1, z1, h["rise"], arc_segments)
                zt = h["zt"]
                left = [(x0, z) for z in zrange(z1, zt)]
                top = [(x, zt) for x in xrange_(x0, x1)][1:-1]
                right = [(x1, z) for z in reversed(zrange(z1, zt))]
                inner = list(reversed(arc))[1:-1]
                outline = left + top + right + inner
                self.poly_n([(x, yf, z) for (x, z) in outline], FRONT)
                self.poly_n([(x, yb, z) for (x, z) in outline], BACK)
                c = x1 - x0
                R = (c * c / 4 + h["rise"] ** 2) / (2 * h["rise"])
                xc, zc = (x0 + x1) / 2, z1 + h["rise"] - R
                for k in range(len(arc) - 1):
                    (xa, za), (xb, zb) = arc[k], arc[k + 1]
                    inward = (xc - (xa + xb) / 2, 0.0, zc - (za + zb) / 2)
                    self.poly_n([(xa, yb, za), (xb, yb, zb), (xb, yf, zb), (xa, yf, za)], inward)

    # --------------------------------------------------------------- finish
    def finish(self, bevel, M, closed, bevel_angle_deg):
        bm = self.bm
        tag = self.mb.tag
        faces = [f for f in bm.faces if f[tag] == 0]
        verts = list({v for f in faces for v in f.verts})
        bmesh.ops.remove_doubles(bm, verts=verts, dist=self.mb.ctx.weld)
        faces = [f for f in bm.faces if f.is_valid and f[tag] == 0]
        if closed and faces and not self.oriented:
            bmesh.ops.recalc_face_normals(bm, faces=faces)
        if bevel > 0 and faces:
            limit = math.radians(bevel_angle_deg)
            edges = list({e for f in faces for e in f.edges
                          if e.is_manifold and e.calc_face_angle(0.0) > limit})
            if edges:
                bmesh.ops.bevel(bm, geom=edges, offset=bevel, offset_type="OFFSET", segments=1,
                                profile=0.5, affect="EDGES", clamp_overlap=True)
        faces = [f for f in bm.faces if f.is_valid and f[tag] == 0]
        for f in faces:
            f.material_index = self.mi
            f.normal_update()
        assign_uvs(self.mb, faces, self.uv_mode, self.mat)
        if M is not None:
            vs = list({v for f in faces for v in f.verts})
            bmesh.ops.transform(bm, matrix=M, verts=vs)
        self.mb._part_counter += 1
        for f in faces:
            f[tag] = self.mb._part_counter


# ---------------------------------------------------------------------- UVs
def assign_uvs(mb, faces, mode, mat):
    ctx = mb.ctx
    uvl = mb.uv
    kind = mode[0]
    for f in faces:
        n = f.normal
        a = max(range(3), key=lambda i: abs(n[i]))
        cos = [l.vert.co.copy() for l in f.loops]
        if kind == "box":
            tile = mode[1] if len(mode) > 1 and mode[1] else ctx.tile_m.get(mat, 1.0)
            uvs = [box_uv(c, n, a, tile) for c in cos]
        elif kind == "planar":
            uvec, vvec, tile = Vector(mode[1]), Vector(mode[2]), mode[3]
            uvs = [(c.dot(uvec) / tile, c.dot(vvec) / tile) for c in cos]
        elif kind == "trim":
            uvs = trim_uvs(ctx, cos, a, mode[1], mode[2])
        else:
            raise ValueError("unknown uv mode %r" % (mode,))
        for l, uv in zip(f.loops, uvs):
            l[uvl].uv = uv


def box_uv(c, n, a, tile):
    if a == 2:
        u, v = c.x, (c.y if n.z > 0 else -c.y)
    elif a == 1:
        u, v = (-c.x if n.y > 0 else c.x), c.z
    else:
        u, v = (c.y if n.x > 0 else -c.y), c.z
    return (u / tile, v / tile)


def trim_uvs(ctx, cos, a, band_name, u_axis):
    band = ctx.bands[band_name]
    ua = AXES[u_axis]
    others = [i for i in range(3) if i != a]
    if ua != a:
        va = [i for i in others if i != ua][0]
    else:
        ua, va = others
    vmin = min(c[va] for c in cos)
    vmax = max(c[va] for c in cos)
    ext = max(vmax - vmin, 1e-6)
    band_h = (band["v1"] - band["v0"]) * ctx.sheet_m - 2 * ctx.pad_m
    s = min(1.0, band_h / ext)
    v0 = band["v0"] * ctx.sheet_m + ctx.pad_m
    return [(c[ua] / ctx.sheet_m, (v0 + (c[va] - vmin) * s) / ctx.sheet_m) for c in cos]


# ----------------------------------------------------------------- helpers
def segmental_arc(x0, x1, z_spring, rise, segs):
    """Points (x, z) of a segmental arch from (x0, z_spring) over the top to (x1, z_spring)."""
    c = x1 - x0
    R = (c * c / 4 + rise * rise) / (2 * rise)
    xc, zc = (x0 + x1) / 2, z_spring + rise - R
    half = math.asin((c / 2) / R)
    pts = []
    for k in range(segs + 1):
        ang = math.pi / 2 + half - 2 * half * k / segs
        pts.append((xc + R * math.cos(ang), zc + R * math.sin(ang)))
    pts[0] = (x0, z_spring)
    pts[-1] = (x1, z_spring)
    return pts


def arc_z_at(x0, x1, z_spring, rise, x):
    c = x1 - x0
    R = (c * c / 4 + rise * rise) / (2 * rise)
    xc, zc = (x0 + x1) / 2, z_spring + rise - R
    dx = x - xc
    return zc + math.sqrt(max(R * R - dx * dx, 0.0))



def frame_matrix(origin, x_dir, y_dir):
    """Rigid transform mapping local X->x_dir, Y->y_dir, Z->x_dir cross y_dir, then translate."""
    xd = Vector(x_dir).normalized()
    yd = Vector(y_dir).normalized()
    zd = xd.cross(yd)
    m = Matrix((
        (xd.x, yd.x, zd.x, origin[0]),
        (xd.y, yd.y, zd.y, origin[1]),
        (xd.z, yd.z, zd.z, origin[2]),
        (0, 0, 0, 1),
    ))
    return m


def jitter(bm, params, seams, amp_scale=1.0):
    """Hand-made wobble: smooth noise displacement, zero on seam planes so modules still tile."""
    ir = params["irregularity"]
    amp = ir["jitter_m"] * amp_scale
    if amp <= 0:
        return
    freq = ir["frequency"]
    eps = ir["seam_eps"]
    noise.seed_set(ir["seed"])
    offset = Vector((ir["seed"] * 0.013, ir["seed"] * 0.007, ir["seed"] * 0.011))
    for v in bm.verts:
        co = v.co
        if any(abs(co[AXES[ax]] - val) < eps for ax, val in seams):
            continue
        d = noise.noise_vector(co * freq + offset)
        v.co = co + d * amp


def finalize_shading(bm, params):
    limit = math.radians(params["shading"]["sharp_angle_deg"])
    for f in bm.faces:
        f.smooth = True
    for e in bm.edges:
        if not e.is_manifold:
            e.smooth = True
            continue
        e.smooth = e.calc_face_angle(0.0) <= limit
