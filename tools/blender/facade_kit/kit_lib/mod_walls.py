"""Walls, window bays and door bays (storey modules, 2 m x 3 m unless noted)."""
import math

from mathutils import Matrix, Vector

from .common import TRIM, bay_seams, glass_quad, meta, sash_set, sill
from .geo import arc_z_at, segmental_arc

ANCHOR_BAY = "bottom-left-front corner of the bay on the storey line; front face on the wall plane"


def _grid(P):
    g = P["grid"]
    return g["module_w"], g["storey_h"], g["wall_t"]


# ---------------------------------------------------------------- plain walls
def wall_plain(mb, P, wall_mat, width=None):
    W, H, T = _grid(P)
    W = width or W
    ir = P["irregularity"]
    xs = [x for x in ir["wall_subdiv_x"] if x < W]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, (), xs_extra=xs, zs_extra=ir["wall_subdiv_z"])
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def wall_rusticated(mb, P, wall_mat):
    """Banded rustication (Victorian stucco ground floor): deep V channels every band_h."""
    W, H, T = _grid(P)
    r = P["rusticated"]
    n = int(round(H / r["band_h"]))
    prof = [(-T, 0.0), (0.0, 0.0)]
    for k in range(1, n):
        z = k * H / n
        gh, gd = r["groove_h"] / 2, r["groove_d"]
        prof += [(0.0, z - gh), (-gd, z - 0.012), (-gd, z + 0.012), (0.0, z + gh)]
    prof += [(0.0, H), (-T, H)]
    with mb.part(wall_mat, ("box",)) as p:
        p.prism(prof, "x", 0.0, W, segs=4)
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def plinth(mb, P):
    W, _, _ = _grid(P)
    with mb.part("KO_Ashlar", ("box",)) as p:
        p.prism(P["plinth"]["profile"], "x", 0.0, W, segs=4)
    h = max(z for _, z in P["plinth"]["profile"])
    return meta((W, h, 0.16), "bottom of the wall at ground level; stands proud of the wall face",
                [("x", 0.0), ("x", W), ("z", 0.0)])


# ---------------------------------------------------------------- windows
def window_sash(mb, P, wall_mat, glass_mat):
    """Tall Victorian sash: deep reveal, stone sill, flat lintel with keystone."""
    W, H, T = _grid(P)
    S = P["window_sash"]
    ir = P["irregularity"]
    x0 = (W - S["w"]) / 2
    x1 = x0 + S["w"]
    z0, z1 = S["z0"], S["z1"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=z0, z1=z1)],
                    xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"])
    y_r = -S["reveal"]
    sash_set(mb, P, x0, x1, z0, z1, y_r, glass_mat, S["frame_w"], S["frame_d"], S)
    sill(mb, P, x0, x1, z0 + 0.012, S["reveal"] - S["frame_d"] / 2, S["sill_h"], S["sill_proj"],
         S["sill_ext"], S["sill_slope"])
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["medium"]) as p:
        p.box(x0 - S["lintel_ext"], -0.05, z1, x1 + S["lintel_ext"], S["lintel_proj"], z1 + S["lintel_h"])
    xc = (x0 + x1) / 2
    kw = S["keystone_w"]
    with mb.part(TRIM, ("trim", "stone_dressed", "z"), bevel=P["bevel"]["medium"]) as p:
        prof = [(xc - kw * 0.38, z1 - 0.04), (xc + kw * 0.38, z1 - 0.04),
                (xc + kw / 2, z1 + S["keystone_h"]), (xc - kw / 2, z1 + S["keystone_h"])]
        p.prism(prof, "y", -0.05, S["keystone_proj"])
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def window_tenement(mb, P, wall_mat, glass_mat):
    """Edinburgh-style: harled wall, smaller sash, raised dressed-stone margins around the opening."""
    W, H, T = _grid(P)
    S = P["window_tenement"]
    ir = P["irregularity"]
    x0 = (W - S["w"]) / 2
    x1 = x0 + S["w"]
    z0, z1 = S["z0"], S["z1"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=z0, z1=z1)],
                    xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"])
    mw, mp = S["margin_w"], S["margin_proj"]
    med = P["bevel"]["medium"]
    with mb.part(TRIM, ("trim", "stone_dressed", "z"), bevel=med) as p:
        p.box(x0 - mw, -0.04, z0, x0, mp, z1)
        p.box(x1, -0.04, z0, x1 + mw, mp, z1)
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=med) as p:
        p.box(x0 - mw, -0.04, z1, x1 + mw, mp, z1 + mw)
    sash_cfg = dict(P["window_sash"])
    sash_cfg.update(panes_x=2, panes_y_per_sash=1)
    y_r = -S["reveal"]
    sash_set(mb, P, x0, x1, z0, z1, y_r, glass_mat, S["frame_w"], S["frame_d"], sash_cfg)
    sill(mb, P, x0, x1, z0 + 0.012, S["reveal"] - S["frame_d"] / 2, S["sill_h"], S["sill_proj"] + mp,
         S["sill_ext"] + mw)
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def window_arched(mb, P, wall_mat, glass_mat, ring_mat):
    """Warehouse window: segmental brick arch, cast-iron small-pane frame."""
    W, H, T = _grid(P)
    S = P["window_arched"]
    ir = P["irregularity"]
    x0 = (W - S["w"]) / 2
    x1 = x0 + S["w"]
    z0, zs, rise = S["z0"], S["z_spring"], S["rise"]
    zt = zs + rise + S["ring_h"]
    segs = S["arc_segments"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=z0, z1=zs, rise=rise, zt=zt)],
                    xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"], arc_segments=segs)
    # voussoir ring: band between the arc and an offset arc, proud of the wall
    inner = segmental_arc(x0, x1, zs, rise, segs)
    c = x1 - x0
    R = (c * c / 4 + rise * rise) / (2 * rise)
    xc, zc = (x0 + x1) / 2, zs + rise - R
    outer = []
    for (x, z) in inner:
        d = Vector((x - xc, z - zc)).normalized()
        outer.append((x + d.x * S["ring_h"], z + d.y * S["ring_h"]))
    ring = list(inner) + list(reversed(outer))
    with mb.part(ring_mat, ("box",), bevel=P["bevel"]["small"]) as p:
        p.prism(ring, "y", -0.03, S["ring_proj"])
    # iron frame
    y_r = -S["reveal"]
    fw, fd = S["frame_w"], S["frame_d"]
    small = P["bevel"]["small"]
    with mb.part(TRIM, ("trim", "iron_painted", "z"), bevel=small) as p:
        p.box(x0, y_r - fd / 2, z0, x0 + fw, y_r + fd / 2, zs)
        p.box(x1 - fw, y_r - fd / 2, z0, x1, y_r + fd / 2, zs)
        p.box(x0 + fw, y_r - fd / 2, z0, x1 - fw, y_r + fd / 2, z0 + fw)
    in_arc = []
    for (x, z) in inner:
        d = Vector((x - xc, z - zc)).normalized()
        in_arc.append((x - d.x * fw, z - d.y * fw))
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=small) as p:
        p.prism(list(inner) + list(reversed(in_arc)), "y", y_r - fd / 2, y_r + fd / 2)
    bw, bd = S["bar_w"], S["bar_d"]
    ix0, ix1 = x0 + fw, x1 - fw
    with mb.part(TRIM, ("trim", "iron_painted", "z")) as p:
        for k in range(1, S["bars_x"] + 1):
            x = ix0 + (ix1 - ix0) * k / (S["bars_x"] + 1)
            ztop = arc_z_at(x0, x1, zs, rise, x) - fw * 0.5
            p.box(x - bw / 2, y_r - bd / 2, z0 + fw, x + bw / 2, y_r + bd / 2, ztop, skip=("+z", "-z"))
        for k in range(1, S["bars_z"] + 1):
            z = z0 + fw + (zs - z0 - fw) * k / (S["bars_z"] + 1)
            p.box(ix0, y_r - bd / 2, z - bw / 2, ix1, y_r + bd / 2, z + bw / 2, skip=("+x", "-x"))
    with mb.part(glass_mat, ("box", 1.0), closed=False) as p:
        y = y_r - fd / 2 + 0.004
        outline = [(ix0, z0 + fw), (ix1, z0 + fw), (ix1, zs)] + \
                  [pt for pt in reversed(in_arc[1:-1])] + [(ix0, zs)]
        pts = [(x, y, z) for (x, z) in outline]
        p.poly(list(reversed(pts)))
    sill(mb, P, x0, x1, z0 + 0.012, S["reveal"] - fd / 2, S["sill_h"], S["sill_proj"], S["sill_ext"])
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


# ---------------------------------------------------------------- doors
def door_townhouse(mb, P, wall_mat, fanlight_mat):
    """Panelled door with fanlight, moulded stone architrave, hood cornice and a stone step."""
    W, H, T = _grid(P)
    D = P["door_townhouse"]
    ir = P["irregularity"]
    x0 = (W - D["w"]) / 2
    x1 = x0 + D["w"]
    h = D["h"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=0.0, z1=h)],
                    xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"])
    y_r = -D["reveal"]
    ld = D["leaf_d"]
    lh = D["leaf_h"]
    with mb.part(TRIM, ("trim", "wood_painted", "z"), bevel=P["bevel"]["small"]) as p:
        p.box(x0, y_r - ld / 2, 0.0, x1, y_r + ld / 2, lh)
    pi, pg = D["panel_inset"], D["panel_gap"]
    pw = (x1 - x0 - 2 * pi - pg) / 2
    rows = [(0.18, 0.95), (1.12, lh - 0.14)]
    with mb.part(TRIM, ("trim", "wood_painted", "z"), bevel=P["bevel"]["small"]) as p:
        for (za, zb) in rows:
            for c in range(2):
                xa = x0 + pi + c * (pw + pg)
                p.box(xa, y_r + ld / 2 - 0.01, za, xa + pw, y_r + ld / 2 + D["panel_proud"], zb)
    with mb.part(TRIM, ("trim", "wood_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(x0, y_r - ld / 2 - 0.01, lh, x1, y_r + ld / 2 + 0.01, lh + D["transom_h"])
    with mb.part(fanlight_mat, ("box", 1.0), closed=False) as p:
        glass_quad(p, x0, x1, lh + D["transom_h"], h, y_r - 0.01)
    with mb.part(TRIM, ("trim", "wood_painted", "z")) as p:
        for k in (1, 2):
            x = x0 + (x1 - x0) * k / 3
            p.box(x - 0.015, y_r - 0.03, lh + D["transom_h"], x + 0.015, y_r + 0.01, h, skip=("+z", "-z"))
    sw, sp = D["surround_w"], D["surround_proj"]
    med = P["bevel"]["medium"]
    with mb.part(TRIM, ("trim", "stone_dressed", "z"), bevel=med) as p:
        p.box(x0 - sw, -0.04, 0.0, x0, sp, h)
        p.box(x1, -0.04, 0.0, x1 + sw, sp, h)
    zb = h
    with mb.part(TRIM, ("trim", "stone_light", "x"), bevel=med) as p:
        p.box(x0 - sw, -0.04, zb, x1 + sw, sp, zb + sw)
    zb = h + sw
    he, hp, hh = D["hood_ext"], D["hood_proj"], D["hood_h"]
    prof = [(-0.04, zb), (sp, zb), (sp + 0.03, zb + hh * 0.3), (hp, zb + hh * 0.55),
            (hp, zb + hh * 0.85), (hp - 0.02, zb + hh), (-0.04, zb + hh)]
    with mb.part(TRIM, ("trim", "stone_light", "x"), bevel=P["bevel"]["small"]) as p:
        p.prism(prof, "x", x0 - sw - he, x1 + sw + he)
    sx0 = (W - D["step_w"]) / 2
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=med) as p:
        p.box(sx0, y_r, 0.0, sx0 + D["step_w"], D["step_proj"], D["step_h"])
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def door_loading(mb, P, wall_mat):
    """Upper-floor warehouse loading door: plank leaves, strap hinges, iron lintel beam, guard bar."""
    W, H, T = _grid(P)
    D = P["door_loading"]
    ir = P["irregularity"]
    x0 = (W - D["w"]) / 2
    x1 = x0 + D["w"]
    z0, z1 = D["z0"], D["z0"] + D["h"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=z0, z1=z1)],
                    xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"])
    y_r = -D["reveal"]
    ld = D["leaf_d"]
    xm = (x0 + x1) / 2
    with mb.part("KO_Wood", ("box",), bevel=P["bevel"]["small"]) as p:
        p.box(x0 + 0.01, y_r - ld / 2, z0, xm - 0.008, y_r + ld / 2, z1)
        p.box(xm + 0.008, y_r - ld / 2, z0, x1 - 0.01, y_r + ld / 2, z1)
    hw, hl = D["hinge_w"], D["hinge_len"]
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as p:
        for z in (z0 + 0.35, z1 - 0.45):
            p.box(x0 + 0.02, y_r + ld / 2 - 0.005, z, x0 + 0.02 + hl, y_r + ld / 2 + 0.012, z + hw)
            p.box(x1 - 0.02 - hl, y_r + ld / 2 - 0.005, z, x1 - 0.02, y_r + ld / 2 + 0.012, z + hw)
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(x0 - D["beam_ext"], -0.08, z1, x1 + D["beam_ext"], D["beam_proj"], z1 + D["beam_h"])
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(x0 - D["sill_ext"], y_r, z0 - D["sill_h"] + 0.01, x1 + D["sill_ext"], D["sill_proj"], z0 + 0.01)
    r = D["guard_r"]
    with mb.part(TRIM, ("trim", "iron_rust", "x")) as p:
        p.lathe([(r, x0 - 0.06), (r, x1 + 0.06)], 6, (0.05, D["guard_z"]), axis="x")
    return meta((W, H, T), ANCHOR_BAY, bay_seams(W, H))


def door_cart(mb, P, wall_mat):
    """Ground-floor cart entrance, 4 m bay: braced plank doors, iron bressummer, wheel guard stones."""
    _, H, T = _grid(P)
    D = P["door_cart"]
    W = D["module_w"]
    ir = P["irregularity"]
    x0 = (W - D["w"]) / 2
    x1 = x0 + D["w"]
    h = D["h"]
    xs = [0.5 * k for k in range(1, int(W / 0.5))]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, [dict(x0=x0, x1=x1, z0=0.0, z1=h)], xs_extra=xs, zs_extra=ir["wall_subdiv_z"])
    y_r = -D["reveal"]
    ld = D["leaf_d"]
    xm = (x0 + x1) / 2
    leaves = [(x0 + 0.01, xm - 0.01), (xm + 0.01, x1 - 0.01)]
    with mb.part("KO_Wood", ("box",), bevel=P["bevel"]["small"]) as p:
        for (a, b) in leaves:
            p.box(a, y_r - ld / 2, 0.02, b, y_r + ld / 2, h - 0.02)
    bw, bd = D["brace_w"], D["brace_d"]
    yf = y_r + ld / 2
    rails = (0.35, h - 0.45)
    with mb.part(TRIM, ("trim", "wood_raw", "x"), bevel=P["bevel"]["small"]) as p:
        for (a, b) in leaves:
            for z in rails:
                p.box(a + 0.04, yf - 0.01, z, b - 0.04, yf + bd, z + bw)
    for i, (a, b) in enumerate(leaves):
        pa = Vector((a + 0.1, 0.0, rails[0] + bw)) if i == 0 else Vector((b - 0.1, 0.0, rails[0] + bw))
        pb = Vector((b - 0.1, 0.0, rails[1])) if i == 0 else Vector((a + 0.1, 0.0, rails[1]))
        d = pb - pa
        L = d.length
        ang = -math.atan2(d.z, d.x)
        M = Matrix.Translation((pa.x, yf, pa.z)) @ Matrix.Rotation(ang, 4, "Y")
        with mb.part(TRIM, ("trim", "wood_raw", "x"), bevel=P["bevel"]["small"], M=M) as p:
            p.box(0.0, -0.01, -bw / 2, L, bd, bw / 2)
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(x0 - D["beam_ext"], -0.1, h, x1 + D["beam_ext"], D["beam_proj"], h + D["beam_h"])
    gr, gh = D["guard_r"], D["guard_h"]
    with mb.part(TRIM, ("trim", "stone_dressed", "z")) as p:
        for x in (x0 - gr * 0.6, x1 + gr * 0.6):
            p.lathe([(gr, 0.0), (gr * 0.92, gh * 0.6), (gr * 0.6, gh * 0.92), (gr * 0.25, gh)], 8, (x, gr * 0.7))
    return meta((W, H, T), ANCHOR_BAY + " (4 m wide)", bay_seams(W, H))
