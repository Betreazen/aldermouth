"""Attachments: oriel, jetty, iron balcony, hoist beam, drainpipe, hopper, tie plates, catwalk, pipe."""
import math

from mathutils import Vector

from .common import TRIM, glass_quad, meta
from .geo import frame_matrix


def _grid(P):
    g = P["grid"]
    return g["module_w"], g["storey_h"], g["wall_t"]


ANCHOR_ATTACH = "same origin as the 2 m x 3 m bay it is attached to (bottom-left on the wall face line)"


def oriel(mb, P, body_mat, glass_mat):
    """Canted oriel bay on stepped stone corbels, lead-capped hipped top. Hangs below its storey line."""
    W, H, _ = _grid(P)
    o = P["oriel"]
    x0, x1, pj = o["x0"], o["x1"], o["proj"]
    sdx = ((x1 - x0) - o["front_w"]) / 2
    plan = [(x0, 0.0), (x0 + sdx, pj), (x1 - sdx, pj), (x1, 0.0)]
    zb0, zb1 = o["body_z0"], o["body_z1"]
    hb = zb1 - zb0
    t = o["panel_t"]
    for i in range(3):
        a, b = Vector((*plan[i], 0.0)), Vector((*plan[i + 1], 0.0))
        d = b - a
        L = d.length
        xd = d.normalized()
        yd = Vector((-xd.y, xd.x, 0.0))
        M = frame_matrix((a.x, a.y, zb0), xd, yd)
        ww = o["win_w_front"] if i == 1 else o["win_w_side"]
        wx0 = (L - ww) / 2
        wz0, wz1 = o["win_z0"] - zb0, o["win_z1"] - zb0
        with mb.part(body_mat, ("box",), M=M) as p:
            p.wall_grid(L, hb, t, [dict(x0=wx0, x1=wx0 + ww, z0=wz0, z1=wz1)])
        rv = -o["reveal"]
        fw, fd = 0.05, 0.05
        with mb.part(TRIM, ("trim", "wood_painted", "z"), bevel=P["bevel"]["small"], M=M) as p:
            p.box(wx0, rv - fd / 2, wz0, wx0 + fw, rv + fd / 2, wz1)
            p.box(wx0 + ww - fw, rv - fd / 2, wz0, wx0 + ww, rv + fd / 2, wz1)
            p.box(wx0 + fw, rv - fd / 2, wz0, wx0 + ww - fw, rv + fd / 2, wz0 + fw)
            p.box(wx0 + fw, rv - fd / 2, wz1 - fw, wx0 + ww - fw, rv + fd / 2, wz1)
            zm = (wz0 + wz1) / 2
            p.box(wx0 + fw, rv - fd / 2, zm - 0.025, wx0 + ww - fw, rv + fd / 2, zm + 0.025)
        with mb.part(glass_mat, ("box", 1.0), closed=False, M=M) as p:
            glass_quad(p, wx0 + fw, wx0 + ww - fw, wz0 + fw, wz1 - fw, rv - fd / 2 + 0.004)

    def inset_plan(ins, back=-0.10):
        k = ins * 0.6
        return [(x0 + ins, back), (x0 + ins, 0.0), (x0 + sdx + k, pj - ins), (x1 - sdx - k, pj - ins),
                (x1 - ins, 0.0), (x1 - ins, back)]

    tiers = [[zb0, 0.0, -0.03]] + o["corbel_tiers"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        for (zt, zb, ins) in tiers:
            p.prism(inset_plan(ins), "z", zb, zt)
        zc = zb1
        p.prism(inset_plan(-o["cornice_proj"]), "z", zc, zc + o["cornice_h"])
    zr = zb1 + o["cornice_h"]
    cpj = -o["cornice_proj"]
    op = inset_plan(cpj, back=-0.05)
    p0, p1, p2, p3 = op[1], op[2], op[3], op[4]
    p0 = (p0[0], -0.05)
    p3 = (p3[0], -0.05)
    r1 = (p1[0], -0.05, zr + o["roof_rise"])
    r2 = (p2[0], -0.05, zr + o["roof_rise"])
    b0, b1, b2, b3 = [(q[0], q[1], zr) for q in (p0, p1, p2, p3)]
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as p:
        p.poly([b0, b3, b2, b1])
        p.poly([b1, b2, r2, r1])
        p.poly([b0, b1, r1])
        p.poly([b2, b3, r2])
        p.poly([b3, b0, r1, r2])
    return meta((x1 - x0, zr + o["roof_rise"] - o["corbel_tiers"][-1][1], pj + o["cornice_proj"]),
                ANCHOR_ATTACH + "; place in front of a plain wall bay, corbels hang into the storey below",
                [("y", 0.0)], jitter=0.6)


def jetty(mb, P, wall_mat):
    """Jettied upper storey: the whole wall steps forward over a timber bressummer on stone corbels."""
    W, H, T = _grid(P)
    j = P["jetty"]
    pj = j["proj"]
    ir = P["irregularity"]
    with mb.part(wall_mat, ("box",)) as p:
        p.wall_grid(W, H, T, (), xs_extra=ir["wall_subdiv_x"], zs_extra=ir["wall_subdiv_z"], y_front=pj)
    bh = j["beam_h"]
    with mb.part(TRIM, ("trim", "wood_raw", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(0.0, -0.05, -bh, W, pj + j["beam_proj"], 0.0)
    th = j["corbel_tier_h"]
    nt = j["corbel_tiers"]
    cw = j["corbel_w"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        for k in range(j["corbel_count"]):
            xc = W * (k + 0.5) / j["corbel_count"]
            for t in range(nt):
                y1 = pj * (1.0 - t / nt)
                p.box(xc - cw / 2, -0.04, -bh - th * (t + 1), xc + cw / 2, y1, -bh - th * t)
    return meta((W, H + bh + th * nt, T + pj),
                "bottom-left-front on the storey line of the plain wall below; the wall face is pushed to +proj",
                [("x", 0.0), ("x", W), ("z", H), ("z", 0.0)])


def balcony(mb, P):
    W, _, _ = _grid(P)
    b = P["balcony"]
    d, st = b["depth"], b["slab_t"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["medium"]) as p:
        p.box(0.0, -0.05, -st, W, d, 0.0)
    bw, bh = b["bracket_w"], b["bracket_h"]
    brk = [(0.0, -st), (d * 0.85, -st), (d * 0.75, -st - 0.05), (d * 0.35, -st - bh * 0.45), (0.0, -st - bh)]
    with mb.part(TRIM, ("trim", "iron_painted", "y")) as p:
        for k in range(b["bracket_count"]):
            xc = 0.15 + (W - 0.3) * k / (b["bracket_count"] - 1)
            p.prism(brk, "x", xc - bw / 2, xc + bw / 2)
    rw, rh, pw = b["rail_w"], b["rail_h"], b["post_w"]
    yf = d - 0.06
    xl, xr = 0.06, W - 0.06
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        for z in (b["bottom_rail_z"], rh - rw):
            p.box(xl, yf - rw / 2, z, xr, yf + rw / 2, z + rw)
            p.box(xl - rw / 2, 0.0, z, xl + rw / 2, yf, z + rw)
            p.box(xr - rw / 2, 0.0, z, xr + rw / 2, yf, z + rw)
        for x in (xl, xr):
            p.box(x - pw / 2, yf - pw / 2, 0.0, x + pw / 2, yf + pw / 2, rh)
    bwi = b["baluster_w"]
    z0, z1 = b["bottom_rail_z"] + rw, rh - rw
    with mb.part(TRIM, ("trim", "iron_painted", "z"), closed=False) as p:
        n = int((xr - xl) / b["baluster_pitch"])
        for k in range(1, n):
            x = xl + (xr - xl) * k / n
            p.box(x - bwi / 2, yf - bwi / 2, z0, x + bwi / 2, yf + bwi / 2, z1, skip=("+z", "-z"))
        m = int(yf / b["baluster_pitch"])
        for k in range(1, m):
            y = yf * k / m
            for x in (xl, xr):
                p.box(x - bwi / 2, y - bwi / 2, z0, x + bwi / 2, y + bwi / 2, z1, skip=("+z", "-z"))
    fr = b["finial_r"]
    with mb.part(TRIM, ("trim", "iron_painted", "z")) as p:
        for x in (xl, xr):
            p.lathe([(fr * 0.5, rh), (fr, rh + fr * 0.8), (fr * 0.7, rh + fr * 1.6), (0.0, rh + fr * 2.2)], 6,
                    (x, yf))
    return meta((W, rh + b["bracket_h"], d), "floor line of the storey on the wall face line (slab top at z=0)",
                [("x", 0.0), ("x", W)], jitter=0.5)


def hoist_beam(mb, P):
    """Cathead: timber beam with pulley and hook under a small monopitch hood (sits over a loading door)."""
    W, _, _ = _grid(P)
    h = P["hoist_beam"]
    zb = h["z_base"]
    xc = W / 2
    bw, bh = h["beam_w"], h["beam_h"]
    with mb.part(TRIM, ("trim", "wood_raw", "y"), bevel=P["bevel"]["medium"]) as p:
        p.box(xc - bw / 2, -h["beam_tail"], zb, xc + bw / 2, h["beam_len"], zb + bh)
    yp = h["beam_len"] - 0.18
    zp = zb - h["pulley_r"] - 0.06
    with mb.part(TRIM, ("trim", "iron_painted", "z")) as p:
        p.box(xc - bw / 2 - 0.015, yp - 0.03, zp, xc - bw / 2 + 0.005, yp + 0.03, zb + 0.02)
        p.box(xc + bw / 2 - 0.005, yp - 0.03, zp, xc + bw / 2 + 0.015, yp + 0.03, zb + 0.02)
    with mb.part(TRIM, ("trim", "iron_rust", "x")) as p:
        r, pw = h["pulley_r"], h["pulley_w"]
        p.lathe([(r * 0.3, xc - pw / 2 - 0.02), (r, xc - pw / 2), (r, xc + pw / 2), (r * 0.3, xc + pw / 2 + 0.02)],
                10, (yp, zp), axis="x")
    with mb.part(TRIM, ("trim", "iron_rust", "z")) as p:
        y = yp + h["pulley_r"]
        p.box(xc - 0.012, y - 0.012, zp - h["hook_drop"], xc + 0.012, y + 0.012, zp)
        zk = zp - h["hook_drop"]
        p.box(xc - 0.02, y - 0.02, zk - 0.12, xc + 0.02, y + 0.02, zk)
        p.box(xc - 0.02, y + 0.02, zk - 0.12, xc + 0.02, y + 0.10, zk - 0.08)
        p.box(xc - 0.02, y + 0.06, zk - 0.08, xc + 0.02, y + 0.10, zk - 0.02)
    zw, ze, hp, ht = zb + h["hood_z_wall"], zb + h["hood_z_eave"], h["hood_proj"], h["hood_t"]
    slope = Vector((0.0, -(hp + 0.05), zw - ze)).normalized()
    uv = ("planar", (1.0, 0.0, 0.0), tuple(slope), 1.0)
    with mb.part("KO_Slate", uv) as p:
        p.prism([(-0.05, zw), (hp, ze), (hp, ze - ht), (-0.05, zw - ht)], "x", xc - h["hood_w"] / 2,
                xc + h["hood_w"] / 2, segs=2)
    with mb.part("KO_Wood", ("box",)) as p:
        for s in (-1, 1):
            x = xc + s * (h["hood_w"] / 2 - 0.03)
            p.prism([(0.0, zb + bh), (hp - 0.1, ze - ht), (0.0, zw - ht)], "x", x - 0.025, x + 0.025)
    return meta((h["hood_w"], zw - zb + 0.6, hp), ANCHOR_ATTACH + "; normally the top loading-door bay",
                [("y", -h["beam_tail"])], jitter=0.7)


def drainpipe(mb, P):
    d = P["drainpipe"]
    r, oy, L = d["r"], d["offset_y"], d["length"]
    with mb.part(TRIM, ("trim", "iron_painted", "z"), closed=False) as p:
        p.lathe([(r, 0.0), (r, L)], d["sides"], (0.0, oy), caps=False)
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as p:
        for z in d["collar_z"]:
            p.lathe([(d["collar_r"], z), (d["collar_r"], z + d["collar_h"])], d["sides"], (0.0, oy))
            p.box(-d["ear_w"] / 2, 0.0, z + 0.005, d["ear_w"] / 2, oy, z + d["ear_h"])
    return meta((0.12, L, oy + r), "pipe axis on the module origin X, at the wall face line; stack per 3 m",
                [("z", 0.0), ("z", L)], jitter=0.4)


def hopper(mb, P):
    h = P["hopper"]
    oy = P["drainpipe"]["offset_y"]
    wt, wb, hh, dt, db = h["w_top"] / 2, h["w_bot"] / 2, h["h"], h["d_top"], h["d_bot"]
    v = [(-wb, 0.0, 0.0), (wb, 0.0, 0.0), (wb, db, 0.0), (-wb, db, 0.0),
         (-wt, 0.0, hh), (wt, 0.0, hh), (wt, dt, hh), (-wt, dt, hh)]
    faces = [(0, 3, 2, 1), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        for f in faces:
            p.poly([v[i] for i in f])
        p.box(-wt - 0.02, -0.01, hh, wt + 0.02, dt + 0.02, hh + 0.05)
    r = P["drainpipe"]["r"]
    with mb.part(TRIM, ("trim", "iron_painted", "z")) as p:
        p.lathe([(r, -0.15), (r, 0.02)], 8, (0.0, oy))
    return meta((h["w_top"], hh + 0.05, dt), "centred on the pipe axis X; place on top of the last drainpipe",
                [], jitter=0.3)


def tie_plate_round(mb, P):
    t = P["tie_plate"]
    with mb.part(TRIM, ("trim", "iron_rust", "x"), bevel=0.004) as p:
        p.lathe([(t["r"], 0.0), (t["r"], t["t"])], t["sides"], (0.0, 0.0), axis="y")
    with mb.part(TRIM, ("trim", "iron_rust", "x")) as p:
        p.lathe([(t["boss_r"], t["t"] - 0.005), (t["boss_r"] * 0.85, t["t"] + t["boss_t"] * 0.6),
                 (t["boss_r"] * 0.4, t["t"] + t["boss_t"])], 6, (0.0, 0.0), axis="y")
    return meta((2 * t["r"], 2 * t["r"], t["t"] + t["boss_t"]),
                "centre of the plate on the wall face (decal-like, 2 cm proud)", [], jitter=0.0)


def tie_plate_cross(mb, P):
    t = P["tie_plate"]
    L, w = t["cross_len"], t["cross_w"]
    for ang in (45.0, -45.0):
        a = math.radians(ang)
        M = frame_matrix((0.0, 0.0, 0.0), (math.cos(a), 0.0, math.sin(a)), (0.0, 1.0, 0.0))
        with mb.part(TRIM, ("trim", "iron_rust", "x"), bevel=0.006, M=M) as p:
            p.box(-L / 2, 0.0, -w / 2, L / 2, t["t"], w / 2)
    with mb.part(TRIM, ("trim", "iron_rust", "x")) as p:
        p.lathe([(t["boss_r"], t["t"] - 0.005), (t["boss_r"] * 0.85, t["t"] + t["boss_t"] * 0.6),
                 (t["boss_r"] * 0.4, t["t"] + t["boss_t"])], 6, (0.0, 0.0), axis="y")
    return meta((L * 0.75, L * 0.75, t["t"] + t["boss_t"]), "centre of the cross on the wall face", [], jitter=0.0)


def catwalk(mb, P):
    W, _, _ = _grid(P)
    c = P["catwalk"]
    d, dt = c["depth"], c["deck_t"]
    with mb.part("KO_Grate", ("box",)) as p:
        p.box(0.0, 0.0, -dt, W, d, 0.0)
    pw, rw = c["post_w"], c["rail_w"]
    yr = d - pw / 2 - 0.01
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(0.0, d - 0.012, -dt - 0.04, W, d, c["toe_h"])
        for z in (c["mid_rail_z"], c["rail_h"] - rw):
            p.box(0.0, yr - rw / 2, z, W, yr + rw / 2, z + rw)
        for x in (pw / 2 + 0.005, W / 2):
            p.box(x - pw / 2, yr - pw / 2, 0.0, x + pw / 2, yr + pw / 2, c["rail_h"])
    sw = c["strut_w"]
    for x in (W * 0.25, W * 0.75):
        a = Vector((x, 0.0, -c["strut_drop"]))
        b = Vector((x, d * 0.85, -dt))
        L = (b - a).length
        M = frame_matrix(tuple(a), tuple((b - a).normalized()), (1.0, 0.0, 0.0))
        with mb.part(TRIM, ("trim", "iron_painted", "x"), M=M) as p:
            p.box(0.0, -sw / 2, -sw / 2, L, sw / 2, sw / 2)
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as p:
        p.box(0.0, -0.02, -0.1, W, 0.04, -dt)
        for x in (W * 0.25, W * 0.75):
            p.box(x - 0.08, -0.01, -c["strut_drop"] - 0.12, x + 0.08, 0.02, -c["strut_drop"] + 0.12)
    return meta((W, c["rail_h"] + c["strut_drop"], d),
                "walking surface level on the wall face line (deck top at z=0); one post per module",
                [("x", 0.0), ("x", W)], jitter=0.5)


def pipe(mb, P):
    W, _, _ = _grid(P)
    c = P["pipe"]
    r, oy = c["r"], c["offset_y"]
    with mb.part(TRIM, ("trim", "iron_rust", "x"), closed=False) as p:
        p.lathe([(r, 0.0), (r, W)], c["sides"], (oy, 0.0), axis="x", caps=False)
    with mb.part(TRIM, ("trim", "iron_rust", "x")) as p:
        p.lathe([(c["flange_r"], -c["flange_t"] / 2), (c["flange_r"], c["flange_t"] / 2)], c["sides"], (oy, 0.0),
                axis="x")
    sw = c["strap_w"]
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as p:
        p.box(W / 2 - sw / 2, -0.01, -r - 0.05, W / 2 + sw / 2, oy + 0.03, -r)
        p.box(W / 2 - 0.1, -0.01, -r - 0.12, W / 2 + 0.1, 0.02, -r + 0.02)
    return meta((W, 2 * c["flange_r"], oy + c["flange_r"]),
                "pipe run start: axis at height 0 on the wall face line, X along the run", [("x", 0.0), ("x", W)],
                jitter=0.6)
