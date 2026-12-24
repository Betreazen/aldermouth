"""Навесное и мелочь набора фасадов v2 (план): эркер, консоль выноса, балконы, балка тали,
мостики, трубы, водостоки ярусом, воронка, башмак, анкерные шайбы, ставни.

Кадр — как у вставок (v2_openings): X вдоль фасада, Z вверх, лицо стены Y=0 смотрит в +Y, тело стены Y<0.
Всё — на trim-листе (у эркера ещё стекло): один материал на деталь. Числа — kit2_params.json -> details
(ставни — surrounds.shutter_pair), размеры навесного — строка kit2_modules.json.
"""
import math

import bmesh
from mathutils import Matrix, Vector

from .geo import frame_matrix
from .v2_openings import ANCHOR_OPENING, Kit, _surround_info
from .v2_trims import ANCHOR_RUN, ANCHOR_STACK, half_lathe, part_info

ANCHOR_FLOOR = "floor_left_on_wall_face"
ANCHOR_CENTER = "center_on_wall_face"
ANCHOR_CORBEL = "corbel_top_center_on_wall_face"
ANCHOR_STACK_TOP = "stack_top"


def _info(P: dict, anchor: str, seams: list, frame: dict, **extra) -> dict:
    return part_info("detail", anchor, seams, P["details"]["common"]["jitter"], frame, **extra)


# ------------------------------------------------------------------ ставни
def shutter_pair(mb, P: dict, row: dict) -> dict:
    """Ставни декоративного окна w x h: две филёнчатые створки распахнуты и лежат на лице стены по бокам проёма."""
    k, S = Kit(P), P["surrounds"]["shutter_pair"]
    w, h, t = row["w"], row["h"], S["leaf_t"]
    lw, sw, rw = w / 2, S["stile_w"], S["rail_w"]
    zm = h * S["mid_rail_ratio"]
    rails = ((0.0, rw), (zm - rw / 2, zm + rw / 2), (h - rw, h))
    panels = ((rw, zm - rw / 2), (zm + rw / 2, h - rw))
    for x0 in (-S["gap"] - lw, w + S["gap"]):
        x1 = x0 + lw
        with k.part(mb, S["band"], "z", closed=False) as p:
            p.box(x0, 0.0, 0.0, x0 + sw, t, h, skip=("-y",))
            p.box(x1 - sw, 0.0, 0.0, x1, t, h, skip=("-y",))
        with k.part(mb, S["band"], "x", closed=False) as p:
            for za, zb in rails:
                p.box(x0 + sw, 0.0, za, x1 - sw, t, zb, skip=("-y", "-x", "+x"))
        with k.part(mb, S["band"], "z", closed=False) as p:
            y = t - S["panel_recess"]
            for za, zb in panels:
                p.poly_n([(x0 + sw, y, za), (x1 - sw, y, za), (x1 - sw, y, zb), (x0 + sw, y, zb)], (0, 1, 0))
    return _surround_info(P, ANCHOR_OPENING, {"bottom": 0.0, "top": h, "x0": 0.0, "x1": w}, [])


# ------------------------------------------------------------------ эркер и вынос
def _oriel_facet(mb, k: Kit, O: dict, a: Vector, b: Vector, ww: float, splits: list) -> None:
    d = b - a
    L = d.length
    xd = d.normalized()
    M = frame_matrix((a.x, a.y, O["body_z0"]), xd, (-xd.y, xd.x, 0.0))
    hb = O["body_z1"] - O["body_z0"]
    wx0, wz0, wz1 = (L - ww) / 2, O["win_z0"] - O["body_z0"], O["win_z1"] - O["body_z0"]
    with k.part(mb, O["body_band"], "x", M=M) as p:
        p.wall_grid(L, hb, O["panel_t"], [dict(x0=wx0, x1=wx0 + ww, z0=wz0, z1=wz1)], zs_extra=splits)
    rv, fw, fd = -O["reveal"], O["frame_w"], O["frame_d"]
    y0, y1 = rv - fd / 2, rv + fd / 2
    zm = (wz0 + wz1) / 2
    with k.part(mb, O["frame_band"], "z", M=M) as p:
        p.box(wx0, y0, wz0, wx0 + fw, y1, wz1)
        p.box(wx0 + ww - fw, y0, wz0, wx0 + ww, y1, wz1)
    with k.part(mb, O["frame_band"], "x", M=M) as p:
        for za, zb in ((wz0, wz0 + fw), (wz1 - fw, wz1), (zm - O["transom_h"] / 2, zm + O["transom_h"] / 2)):
            p.box(wx0 + fw, y0, za, wx0 + ww - fw, y1, zb, skip=("-x", "+x"))
    with mb.part(k.glass, ("box",), closed=False, M=M) as p:
        y = y0 + k.glass_off
        p.poly_n([(wx0 + fw, y, wz0 + fw), (wx0 + ww - fw, y, wz0 + fw), (wx0 + ww - fw, y, wz1 - fw),
                  (wx0 + fw, y, wz1 - fw)], (0, 1, 0))


def oriel(mb, P: dict, row: dict) -> dict:
    """Гранёный эркер (v1): три грани с окнами, ступенчатые консоли, карниз, свинцовая шатровая крыша.
    Начало — левый нижний угол отверстия в стене под эркер."""
    k, O = Kit(P), P["details"]["oriel"]
    x0, x1, pj = O["x0"], O["x1"], O["proj"]
    sdx = ((x1 - x0) - O["front_w"]) / 2
    plan = [Vector((x0, 0.0, 0.0)), Vector((x0 + sdx, pj, 0.0)), Vector((x1 - sdx, pj, 0.0)), Vector((x1, 0.0, 0.0))]
    hb = O["body_z1"] - O["body_z0"]
    span = k.span(O["body_band"])
    splits = [span * i for i in range(1, math.ceil(hb / span))]
    for i in range(3):
        _oriel_facet(mb, k, O, plan[i], plan[i + 1], O["win_w_front"] if i == 1 else O["win_w_side"], splits)

    def inset_plan(ins, back):
        kk = ins * O["corbel_inset_ratio"]
        return [(x0 + ins, back), (x0 + ins, 0.0), (x0 + sdx + kk, pj - ins), (x1 - sdx - kk, pj - ins),
                (x1 - ins, 0.0), (x1 - ins, back)]

    zb0, zb1 = O["body_z0"], O["body_z1"]
    tiers = [[zb0, 0.0, O["base_tier_inset"]]] + O["corbel_tiers"]
    with k.part(mb, O["body_band"], "x", bevel=P["bevel"]["small"]) as p:
        for zt, zb, ins in tiers:
            p.prism(inset_plan(ins, -O["corbel_back"]), "z", zb, zt)
        p.prism(inset_plan(-O["cornice_proj"], -O["corbel_back"]), "z", zb1, zb1 + O["cornice_h"])
    zr, rb = zb1 + O["cornice_h"], O["roof_back"]
    op = inset_plan(-O["cornice_proj"], -rb)
    q0, q1, q2, q3 = (op[1][0], -rb), op[2], op[3], (op[4][0], -rb)
    b0, b1, b2, b3 = [(q[0], q[1], zr) for q in (q0, q1, q2, q3)]
    r1, r2 = (q1[0], -rb, zr + O["roof_rise"]), (q2[0], -rb, zr + O["roof_rise"])
    with k.part(mb, O["roof_band"], "x") as p:
        for face in ([b0, b3, b2, b1], [b1, b2, r2, r1], [b0, b1, r1], [b2, b3, r2], [b3, b0, r1, r2]):
            p.poly(face)
    bmesh.ops.translate(mb.bm, vec=(-x0, 0.0, -zb0), verts=list(mb.bm.verts))
    return _info(P, ANCHOR_OPENING, [("y", 0.0)], {}, opening_m=[round(x1 - x0, 4), round(hb, 4)])


def jetty_corbel(mb, P: dict, row: dict) -> dict:
    """Ступенчатая каменная консоль под прогоном выноса; z = 0 — низ прогона, ось консоли на X = 0."""
    k, J = Kit(P), P["details"]["jetty_corbel"]
    w, th, nt = J["w"], J["tier_h"], J["tiers"]
    with k.part(mb, J["band"], "x", bevel=P["bevel"]["small"]) as p:
        for t in range(nt):
            p.box(-w / 2, -J["back"], -th * (t + 1), w / 2, J["proj"] * (1.0 - t / nt), -th * t)
    return _info(P, ANCHOR_CORBEL, [("z", 0.0)], {})


# ------------------------------------------------------------------ балкон, балка тали, мостик
def balcony(mb, P: dict, row: dict) -> dict:
    """Решётка и кронштейны балкона шириной w и глубиной depth (строка реестра); плиту строит сборщик."""
    k, B = Kit(P), P["details"]["balcony"]
    band = B["band"]
    W, d, st = row["w"], row["depth"], B["slab_t"]
    bw, bh = B["bracket_w"], B["bracket_h"]
    brk = [(d * fy, -st + bh * fz) for fy, fz in B["bracket_profile"]]
    edge = B["bracket_edge_m"]
    n = max(2, round((W - 2 * edge) / B["bracket_pitch_m"]) + 1)
    with k.part(mb, band, "y") as p:
        for i in range(n):
            xc = edge + (W - 2 * edge) * i / (n - 1)
            p.prism(brk, "x", xc - bw / 2, xc + bw / 2)
    rw, rh, pw = B["rail_w"], B["rail_h"], B["post_w"]
    yf = d - B["edge_inset"]
    xl, xr = B["edge_inset"], W - B["edge_inset"]
    with k.part(mb, band, "x") as p:
        for z in (B["bottom_rail_z"], rh - rw):
            p.box(xl, yf - rw / 2, z, xr, yf + rw / 2, z + rw)
            for x in (xl, xr):
                p.box(x - rw / 2, 0.0, z, x + rw / 2, yf - rw / 2, z + rw)
        for x in (xl, xr):
            p.box(x - pw / 2, yf - pw / 2, 0.0, x + pw / 2, yf + pw / 2, rh)
    bwi, z0, z1 = B["baluster_w"], B["bottom_rail_z"] + rw, rh - rw
    with k.part(mb, band, "z", closed=False) as p:
        nf = round((xr - xl) / B["baluster_pitch"])
        bars = [(xl + (xr - xl) * i / nf, yf) for i in range(1, nf)]
        ns = round(yf / B["baluster_pitch"])
        bars += [(x, yf * i / ns) for i in range(1, ns) for x in (xl, xr)]
        for x, y in bars:
            p.box(x - bwi / 2, y - bwi / 2, z0, x + bwi / 2, y + bwi / 2, z1, skip=("+z", "-z"))
    fr = B["finial_r"]
    with k.part(mb, band, "z") as p:
        for x in (xl, xr):
            p.lathe([(fr * a, rh + fr * b) for a, b in B["finial_profile"]], B["finial_sides"], (x, yf))
    return _info(P, ANCHOR_FLOOR, [("y", 0.0)], {"rust": 0.0})


def hoist_beam(mb, P: dict, row: dict) -> dict:
    """Балка тали над погрузочным проёмом w: брус, блок, крюк, дощатый козырёк на кронштейнах.
    Начало — левый верхний угол проёма."""
    k, H = Kit(P), P["details"]["hoist_beam"]
    xc, zb = row["w"] / 2, H["z_base"]
    bw, bh = H["beam_w"], H["beam_h"]
    with k.part(mb, H["beam_band"], "y", bevel=P["bevel"]["medium"]) as p:
        p.box(xc - bw / 2, -H["beam_tail"], zb, xc + bw / 2, H["beam_len"], zb + bh)
    yp = H["beam_len"] - H["pulley_from_end"]
    zp = zb - H["pulley_r"] - H["pulley_drop"]
    ht, hw = H["hanger_t"], H["hanger_w"]
    with k.part(mb, H["iron_band"], "z") as p:
        for s in (-1.0, 1.0):
            xa = xc + s * bw / 2
            p.box(xa, yp - hw / 2, zp, xa + s * ht, yp + hw / 2, zb + bh / 2)
    r, pw, hub, hubw = H["pulley_r"], H["pulley_w"], H["pulley_hub_ratio"], H["pulley_hub_w"]
    with k.part(mb, H["rust_band"], "x") as p:
        p.lathe([(r * hub, xc - pw / 2 - hubw), (r, xc - pw / 2), (r, xc + pw / 2), (r * hub, xc + pw / 2 + hubw)],
                H["pulley_sides"], (yp, zp), axis="x")
    y = yp + r
    zk = zp - H["hook_drop"]
    rw, kw, kl, kr = H["rod_w"], H["hook_w"], H["hook_len"], H["hook_reach"]
    with k.part(mb, H["rust_band"], "z") as p:
        p.box(xc - rw / 2, y - rw / 2, zk, xc + rw / 2, y + rw / 2, zp)
        p.box(xc - kw / 2, y - kw / 2, zk - kl, xc + kw / 2, y + kw / 2, zk)
        p.box(xc - kw / 2, y + kw / 2, zk - kl, xc + kw / 2, y + kr + kw / 2, zk - kl + kw)
        p.box(xc - kw / 2, y + kr - kw / 2, zk - kl + kw, xc + kw / 2, y + kr + kw / 2, zk - kl + 2 * kw)
    zw, ze, hp, ht = zb + H["hood_z_wall"], zb + H["hood_z_eave"], H["hood_proj"], H["hood_t"]
    hood = [(-H["hood_back"], zw), (hp, ze), (hp, ze - ht), (-H["hood_back"], zw - ht)]
    n = math.ceil(H["hood_w"] / k.span(H["beam_band"]))
    x0 = xc - H["hood_w"] / 2
    step = H["hood_w"] / n
    with k.part(mb, H["beam_band"], "y") as p:
        for i in range(n):
            p.prism(hood, "x", x0 + i * step + (k.gap / 2 if i else 0.0), x0 + (i + 1) * step - (k.gap / 2 if i < n - 1 else 0.0))
    with k.part(mb, H["beam_band"], "y") as p:
        for s in (-1.0, 1.0):
            x = xc + s * (H["hood_w"] / 2 - H["bracket_w"])
            p.prism([(0.0, zb + bh), (hp - H["bracket_inset"], ze - ht), (0.0, zw - ht)], "x",
                    x - H["bracket_w"] / 2, x + H["bracket_w"] / 2)
    return _info(P, "opening_top_left_on_wall_face", [("y", -H["beam_tail"])], {"rust": zp})


def catwalk(mb, P: dict, row: dict) -> dict:
    """Решётчатый мостик длиной run: настил полосами, бортик, перила, стойки, подкосы к стене."""
    k, C = Kit(P), P["details"]["catwalk"]
    W, d, dt = float(row["run"]), C["depth"], C["deck_t"]
    n = math.ceil(d / k.span(C["deck_band"]))
    with k.part(mb, C["deck_band"], "x") as p:
        for i in range(n):
            p.box(0.0, d * i / n + (k.gap / 2 if i else 0.0), -dt, W, d * (i + 1) / n - (k.gap / 2 if i < n - 1 else 0.0), 0.0)
    pw, rw = C["post_w"], C["rail_w"]
    yr = d - pw / 2
    wp0, wp1, wpz = C["wall_plate"]
    fw, fh, ft = C["foot"]
    with k.part(mb, C["band"], "x") as p:
        p.box(0.0, d - C["toe_t"], -dt - C["toe_drop"], W, d, C["toe_h"])
        for z in (C["mid_rail_z"], C["rail_h"] - rw):
            p.box(0.0, yr - rw / 2, z, W, yr + rw / 2, z + rw)
        for i in range(round(W / C["post_pitch"])):
            x = i * C["post_pitch"]
            p.box(x, yr - pw / 2, 0.0, x + pw, yr + pw / 2, C["rail_h"])
        p.box(0.0, wp0, wpz, W, wp1, -dt)
        struts = [(i + 0.5) * C["strut_pitch"] for i in range(round(W / C["strut_pitch"]))]
        for x in struts:
            p.box(x - fw / 2, 0.0, -C["strut_drop"] - fh / 2, x + fw / 2, ft, -C["strut_drop"] + fh / 2)
    sw = C["strut_w"]
    for x in struts:
        a, b = Vector((x, 0.0, -C["strut_drop"])), Vector((x, d * C["strut_reach"], -dt))
        M = frame_matrix(tuple(a), tuple((b - a).normalized()), (1.0, 0.0, 0.0))
        with k.part(mb, C["band"], "x", M=M) as p:
            p.box(0.0, -sw / 2, -sw / 2, (b - a).length, sw / 2, sw / 2)
    return _info(P, ANCHOR_RUN, [("x", 0.0), ("x", W)], {"rust": 0.0}, run_m=row["run"])


# ------------------------------------------------------------------ трубы и водостоки
def pipe_iron(mb, P: dict, row: dict) -> dict:
    """Горизонтальная труба длиной run: ось на высоте 0 и offset_y от лица, фланец в начале, хомут в середине."""
    k, C = Kit(P), P["details"]["pipe_iron"]
    L, r, oy = float(row["run"]), C["r"], C["offset_y"]
    with k.part(mb, C["band"], "x", closed=False) as p:
        p.lathe([(r, 0.0), (r, L)], C["sides"], (oy, 0.0), axis="x", caps=False)
    with k.part(mb, C["band"], "x") as p:
        p.lathe([(C["flange_r"], 0.0), (C["flange_r"], C["flange_t"])], C["sides"], (oy, 0.0), axis="x")
    with k.part(mb, C["strap_band"], "x") as p:
        p.box(L / 2 - C["strap_w"] / 2, 0.0, -r - C["strap_h"], L / 2 + C["strap_w"] / 2, oy, -r)
    return _info(P, ANCHOR_RUN, [("x", 0.0), ("x", L)], {"rust": 0.0}, run_m=row["run"])


def _drain_info(P: dict, D: dict) -> dict:
    H = D["tier_h"]
    return part_info("stack", ANCHOR_STACK, [("z", 0.0), ("z", H)], P["details"]["common"]["jitter"], {"rust": D["collar_z"][0]}, stack_h_m=H)


def drainpipe(mb, P: dict, row: dict) -> dict:
    """Ярус водосточной трубы: ось на X = 0, offset_y от лица; хомут с ушами."""
    k, D = Kit(P), P["details"]["drainpipe"]
    r, oy, H = D["r"], D["offset_y"], D["tier_h"]
    with k.part(mb, D["band"], "z", closed=False) as p:
        p.lathe([(r, 0.0), (r, H)], D["sides"], (0.0, oy), caps=False)
    with k.part(mb, D["band"], "x") as p:
        for z in D["collar_z"]:
            p.lathe([(D["collar_r"], z), (D["collar_r"], z + D["collar_h"])], D["sides"], (0.0, oy))
            p.box(-D["ear_w"] / 2, 0.0, z, D["ear_w"] / 2, oy, z + D["ear_h"])
    return _drain_info(P, D)


def drainpipe_flat(mb, P: dict, row: dict) -> dict:
    """Ярус плоского водостока: полутруба вплотную к стене и полухомут (вынос ≤ 0,05)."""
    k, D = Kit(P), P["details"]["drainpipe_flat"]
    segs = D["sides"] // 2
    with k.part(mb, D["band"], "z", closed=False) as p:
        half_lathe(p, [(D["r"], 0.0), (D["r"], D["tier_h"])], segs, 0.0, D["back"])
    with k.part(mb, D["band"], "x", closed=False) as p:
        for z in D["collar_z"]:
            half_lathe(p, [(D["collar_r"], z), (D["collar_r"], z + D["collar_h"])], segs, 0.0, D["back"], caps=True)
    return _drain_info(P, D)


def drain_hopper(mb, P: dict, row: dict) -> dict:
    """Воронка на верху водостока: ось трубы на X = 0, низ воронки на Z = 0, горловина ниже."""
    k, Hp, D = Kit(P), P["details"]["hopper"], P["details"]["drainpipe"]
    wt, wb, hh, dt, db = Hp["w_top"] / 2, Hp["w_bot"] / 2, Hp["h"], Hp["d_top"], Hp["d_bot"]
    v = [(-wb, 0.0, 0.0), (wb, 0.0, 0.0), (wb, db, 0.0), (-wb, db, 0.0),
         (-wt, 0.0, hh), (wt, 0.0, hh), (wt, dt, hh), (-wt, dt, hh)]
    faces = [(0, 3, 2, 1), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]  # верх закрывает ободок
    o = Hp["rim_over"]
    with k.part(mb, Hp["band"], "x", bevel=P["bevel"]["small"]) as p:
        for f in faces:
            p.poly([v[i] for i in f])
        p.box(-wt - o, 0.0, hh, wt + o, dt + o, hh + Hp["rim_h"])
    with k.part(mb, Hp["band"], "z", closed=False) as p:
        p.lathe([(D["r"], -Hp["neck"]), (D["r"], 0.0)], D["sides"], (0.0, D["offset_y"]), caps=False)
    return _info(P, ANCHOR_STACK_TOP, [], {"rust": hh})


def drain_shoe(mb, P: dict, row: dict) -> dict:
    """Башмак водостока у земли: прямой отрезок и отвод наружу; Z = 0 — земля (нижняя кромка отвода)."""
    k, S, D = Kit(P), P["details"]["shoe"], P["details"]["drainpipe"]
    r, oy, a = D["r"], D["offset_y"], math.radians(S["kick_deg"])
    bend = S["kick_len"] * math.cos(a) + r * math.sin(a)
    with k.part(mb, S["band"], "z", closed=False) as p:
        p.lathe([(r, bend), (r, S["h"])], D["sides"], (0.0, oy), caps=False)
    M = Matrix.Translation((0.0, oy, bend)) @ Matrix.Rotation(a, 4, "X")
    with k.part(mb, S["band"], "z", closed=False, M=M) as p:
        p.lathe([(r, -S["kick_len"]), (r, 0.0)], D["sides"], (0.0, 0.0), caps=False)
    ch = D["collar_h"]
    with k.part(mb, S["band"], "x") as p:  # хомут закрывает клин на стыке колена
        p.lathe([(D["collar_r"], bend - ch / 2), (D["collar_r"], bend + ch / 2)], D["sides"], (0.0, oy))
    return _info(P, ANCHOR_STACK, [("z", S["h"])], {"ground": 0.0})


def _tie_boss(mb, k: Kit, T: dict) -> None:
    prof = [(T["boss_r"] * a, T["t"] + T["boss_t"] * b) for a, b in T["boss_profile"]]
    with k.part(mb, T["band"], "x") as p:
        p.lathe(prof, T["boss_sides"], (0.0, 0.0), axis="y")


def tie_plate_round(mb, P: dict, row: dict) -> dict:
    """Круглая анкерная шайба; начало — центр на лице стены."""
    k, T = Kit(P), P["details"]["tie_plate"]
    with k.part(mb, T["band"], "x", bevel=T["bevel"]) as p:
        p.lathe([(T["r"], 0.0), (T["r"], T["t"])], T["sides"], (0.0, 0.0), axis="y")
    _tie_boss(mb, k, T)
    return _info(P, ANCHOR_CENTER, [("y", 0.0)], {"rust": 0.0})


def tie_plate_cross(mb, P: dict, row: dict) -> dict:
    """Крестовая анкерная накладка (две полосы под ±45°); начало — центр на лице стены."""
    k, T = Kit(P), P["details"]["tie_plate"]
    L, w = T["cross_len"], T["cross_w"]
    for ang in (45.0, -45.0):
        a = math.radians(ang)
        M = frame_matrix((0.0, 0.0, 0.0), (math.cos(a), 0.0, math.sin(a)), (0.0, 1.0, 0.0))
        with k.part(mb, T["band"], "x", bevel=T["bevel"], M=M) as p:
            p.box(-L / 2, 0.0, -w / 2, L / 2, T["t"], w / 2)
    _tie_boss(mb, k, T)
    return _info(P, ANCHOR_CENTER, [("y", 0.0)], {"rust": 0.0})


BUILDERS = {
    "shutter_pair": shutter_pair, "oriel": oriel, "jetty_corbel": jetty_corbel, "balcony": balcony,
    "hoist_beam": hoist_beam, "catwalk": catwalk, "pipe_iron": pipe_iron, "drainpipe": drainpipe,
    "drainpipe_flat": drainpipe_flat, "drain_hopper": drain_hopper, "drain_shoe": drain_shoe,
    "tie_plate_round": tie_plate_round, "tie_plate_cross": tie_plate_cross,
}
