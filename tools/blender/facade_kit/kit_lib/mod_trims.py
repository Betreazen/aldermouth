"""Corners, horizontal trims (string course, plinth, cornices, parapet), roof, gables, chimney."""
import math

from .common import TRIM, meta
from .geo import frame_matrix


def _grid(P):
    g = P["grid"]
    return g["module_w"], g["storey_h"], g["wall_t"]


ANCHOR_CORNER = ("the outer corner of the two wall faces (module authored for the front-LEFT corner; "
                 "rotate in 90 deg steps about the vertical axis for the other corners)")
ANCHOR_TRIM = "left end of the run on the wall face line; X runs along the facade"


# ------------------------------------------------------------------ corners
def corner_quoins(mb, P):
    _, H, _ = _grid(P)
    C = P["corner"]
    n = int(round(H / C["quoin_course_h"]))
    g, qp = C["quoin_gap"] / 2, C["quoin_proj"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["chunky"]) as p:
        for i in range(n):
            z0 = i * C["quoin_course_h"] + g
            z1 = (i + 1) * C["quoin_course_h"] - g
            lf, ls = (C["quoin_long"], C["quoin_short"]) if i % 2 == 0 else (C["quoin_short"], C["quoin_long"])
            p.box(-qp, -ls, z0, lf, qp, z1)
    return meta((C["quoin_long"], H, C["quoin_long"]), ANCHOR_CORNER, [("z", 0.0), ("z", H)], jitter=0.6)


def corner_pilaster(mb, P):
    _, H, _ = _grid(P)
    C = P["corner"]
    w, pp = C["pilaster_w"], C["pilaster_proj"]
    bh, bp = C["pilaster_base_h"], C["pilaster_base_proj"]
    ch, cp = C["pilaster_cap_h"], C["pilaster_cap_proj"]
    chunky = P["bevel"]["chunky"]
    with mb.part(TRIM, ("trim", "stone_light", "z"), bevel=chunky) as p:
        p.box(-pp, -w, bh, w, pp, H - ch)
    with mb.part(TRIM, ("trim", "stone_light", "x"), bevel=chunky) as p:
        p.box(-bp, -w - (bp - pp), 0.0, w + (bp - pp), bp, bh)
        p.box(-cp, -w - (cp - pp), H - ch, w + (cp - pp), cp, H - ch * 0.45)
        p.box(-cp * 0.7, -w - (cp * 0.7 - pp), H - ch * 0.45, w + (cp * 0.7 - pp), cp * 0.7, H)
    return meta((w, H, w), ANCHOR_CORNER, [("z", 0.0), ("z", H)], jitter=0.6)


def corner_inner(mb, P):
    """Concave corner: the return wall face is the plane x=0 facing +X, coming towards the viewer."""
    _, H, _ = _grid(P)
    C = P["corner"]
    n = int(round(H / C["quoin_course_h"]))
    g, ip = C["quoin_gap"] / 2, C["inner_proj"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["medium"]) as p:
        for i in range(n):
            z0 = i * C["quoin_course_h"] + g
            z1 = (i + 1) * C["quoin_course_h"] - g
            la, lb = (C["inner_long"], C["inner_short"]) if i % 2 == 0 else (C["inner_short"], C["inner_long"])
            p.box(0.0, -0.05, z0, la, ip, z1)
            p.box(-0.05, 0.0, z0, ip, lb, z1)
    return meta((C["inner_long"], H, C["inner_long"]),
                "the inner (concave) corner line; front wall along +X, return wall along +Y", [("z", 0.0), ("z", H)],
                jitter=0.6)


def column_iron(mb, P):
    _, H, _ = _grid(P)
    c = P["column_iron"]
    y = c["offset_y"]
    bw = c["base_w"] / 2
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(-bw, y - bw, 0.0, bw, y + bw, c["base_h"])
        aw = c["abacus_w"] / 2
        p.box(-aw, y - aw, H - c["abacus_h"], aw, y + aw, H)
    r0, r1 = c["shaft_r0"], c["shaft_r1"]
    zc = H - c["cap_h"]
    prof = [(r0 * 1.35, c["base_h"]), (r0 * 1.35, c["base_h"] + 0.05), (r0 * 1.1, c["base_h"] + 0.09),
            (r0, c["base_h"] + 0.16), (r1, zc - 0.10), (r1 * 1.25, zc - 0.08), (r1 * 1.25, zc - 0.03),
            (r1, zc), (c["cap_r"] * 0.75, zc + c["cap_h"] * 0.55), (c["cap_r"], H - c["abacus_h"])]
    with mb.part(TRIM, ("trim", "iron_painted", "z")) as p:
        p.lathe(prof, c["sides"], (0.0, y))
    return meta((c["abacus_w"], H, c["abacus_w"]),
                "column axis on the module origin X, standing in front of the wall face (axis at +offset_y)",
                [("z", 0.0), ("z", H)], jitter=0.3)


def beam_iron(mb, P):
    W, _, T = _grid(P)
    b = P["beam_iron"]
    h, fh, fp, wy = b["h"], b["flange_h"], b["flange_proj"], b["web_y"]
    prof = [(-T, 0.0), (fp, 0.0), (fp, fh), (wy, fh), (wy, h - fh), (fp, h - fh), (fp, h), (-T, h)]
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as p:
        p.prism(prof, "x", 0.0, W, segs=2)
    return meta((W, h, T), "bottom-left-front of the beam (beam soffit on the opening head)",
                [("x", 0.0), ("x", W)], jitter=0.3)


# ------------------------------------------------------------- linear trims
def _mitre_corner(mb, P, profile, mat, band_front_axis, band_side_axis, bevel=0.0):
    """Outer mitre block for a linear trim at the front-LEFT corner (fills the corner square)."""
    prof = [(max(y, 0.002), z) for (y, z) in profile]
    uv_f = ("trim", mat[1], band_front_axis) if isinstance(mat, tuple) else ("box",)
    uv_s = ("trim", mat[1], band_side_axis) if isinstance(mat, tuple) else ("box",)
    mname = mat[0] if isinstance(mat, tuple) else mat
    with mb.part(mname, uv_f, bevel=bevel) as p:
        p.prism(prof, "x", 0.0, None, end_fn=lambda y, z: -y)
    side = [(-y, z) for (y, z) in prof]
    with mb.part(mname, uv_s, bevel=bevel) as p:
        p.prism(side, "y", 0.0, None, end_fn=lambda u, w: -u)


def string_course(mb, P):
    W, _, _ = _grid(P)
    prof = P["string_course"]["profile"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x")) as p:
        p.prism(prof, "x", 0.0, W, segs=4)
    zs = [z for _, z in prof]
    return meta((W, max(zs) - min(zs), 0.14), "storey line on the wall face (profile is centred on it)",
                [("x", 0.0), ("x", W)])


def string_course_corner(mb, P):
    _mitre_corner(mb, P, P["string_course"]["profile"], (TRIM, "stone_dressed"), "x", "y")
    return meta((0.1, 0.22, 0.1), ANCHOR_CORNER + "; storey line", [], jitter=0.0)


def plinth_corner(mb, P):
    _mitre_corner(mb, P, P["plinth"]["profile"], "KO_Ashlar", "x", "y")
    return meta((0.1, 0.6, 0.1), ANCHOR_CORNER + "; ground level", [], jitter=0.0)


def cornice_classic(mb, P):
    W, _, _ = _grid(P)
    c = P["cornice_classic"]
    with mb.part(TRIM, ("trim", "stone_light", "x")) as p:
        p.prism(c["profile"], "x", 0.0, W, segs=4)
    n = int(round(W / c["dentil_pitch"]))
    with mb.part(TRIM, ("trim", "stone_light", "x")) as p:
        for k in range(n):
            xa = k * c["dentil_pitch"] + (c["dentil_pitch"] - c["dentil_w"]) / 2
            p.box(xa, 0.12, c["dentil_z0"], xa + c["dentil_w"], c["dentil_proj"], c["dentil_z1"], skip=("+z",))
    m = int(round(W / c["modillion_pitch"]))
    with mb.part(TRIM, ("trim", "stone_light", "y"), bevel=P["bevel"]["small"]) as p:
        for k in range(m):
            xc = (k + 0.5) * c["modillion_pitch"]
            p.prism(c["modillion_profile"], "x", xc - c["modillion_w"] / 2, xc + c["modillion_w"] / 2)
    h = max(z for _, z in c["profile"])
    return meta((W, h, 0.64), "top of the wall on the wall face line; cornice sits on top of the wall",
                [("x", 0.0), ("x", W), ("z", 0.0)], jitter=0.8)


def cornice_classic_corner(mb, P):
    _mitre_corner(mb, P, P["cornice_classic"]["profile"], (TRIM, "stone_light"), "x", "y")
    return meta((0.64, 0.78, 0.64), ANCHOR_CORNER + "; top of the wall", [], jitter=0.0)


def _corbel_lower(c, T):
    """Profile (y, z) of the brick part of the corbel cornice without the brackets."""
    ch, st = c["course_h"], c["course_step"]
    pts = [(-T, 0.0)]
    for i in range(c["courses"]):
        y = st * (i + 1)
        pts += [(y, i * ch), (y, (i + 1) * ch)]
    z_band = c["courses"] * ch + c["bracket_h"]
    band_y = c["bracket_proj"] + 0.02
    zc = z_band + ch
    pts += [(st * c["courses"], z_band), (band_y, z_band), (band_y, zc), (-T, zc)]
    return pts, z_band, zc


def _corbel_coping(c, T, zc):
    return [(-T - 0.03, zc), (c["coping_proj"], zc), (c["coping_proj"], zc + c["coping_h"] * 0.6),
            (c["coping_proj"] - 0.04, zc + c["coping_h"]), (-T - 0.03, zc + c["coping_h"])]


def cornice_corbel(mb, P, brick_mat):
    W, _, T = _grid(P)
    c = P["cornice_corbel"]
    ch, st = c["course_h"], c["course_step"]
    _, z_band, zc = _corbel_lower(c, T)
    with mb.part(brick_mat, ("box",)) as p:
        p.box(0.0, -T, 0.0, W, 0.0, zc)
        for i in range(c["courses"]):
            p.box(0.0, -0.02, i * ch, W, st * (i + 1), (i + 1) * ch)
        p.box(0.0, -0.02, z_band, W, c["bracket_proj"] + 0.02, zc)
    n = int(round(W / c["bracket_pitch"]))
    z0 = c["courses"] * ch
    with mb.part(brick_mat, ("box",), bevel=P["bevel"]["small"]) as p:
        for k in range(n):
            xa = k * c["bracket_pitch"] + (c["bracket_pitch"] - c["bracket_w"]) / 2
            prof = [(-0.02, z0), (st * c["courses"] + 0.03, z0), (c["bracket_proj"], z0 + c["bracket_h"] * 0.5),
                    (c["bracket_proj"], z_band), (-0.02, z_band)]
            p.prism(prof, "x", xa, xa + c["bracket_w"])
    with mb.part(TRIM, ("trim", "stone_dressed", "x")) as p:
        p.prism(_corbel_coping(c, T, zc), "x", 0.0, W, segs=4)
    return meta((W, zc + c["coping_h"], 0.31 + T), "top of the wall on the wall face line",
                [("x", 0.0), ("x", W), ("z", 0.0)], jitter=0.8)


def cornice_corbel_corner(mb, P, brick_mat):
    _, _, T = _grid(P)
    c = P["cornice_corbel"]
    lower, _, zc = _corbel_lower(c, T)
    _mitre_corner(mb, P, lower, brick_mat, "x", "y")
    _mitre_corner(mb, P, _corbel_coping(c, T, zc), (TRIM, "stone_dressed"), "x", "y")
    return meta((0.31, zc + c["coping_h"], 0.31), ANCHOR_CORNER + "; top of the wall", [], jitter=0.0)


def parapet(mb, P, brick_mat):
    W, _, _ = _grid(P)
    c = P["parapet"]
    t, h = c["t"], c["h"]
    with mb.part(brick_mat, ("box",)) as p:
        p.wall_grid(W, h, t, (), xs_extra=[0.5, 1.0, 1.5])
    co, chh, rdg = c["coping_over"], c["coping_h"], c["coping_ridge"]
    prof = [(-t - co, h), (co, h), (co, h + chh * 0.6), (-t / 2, h + chh * 0.6 + rdg), (-t - co, h + chh * 0.6)]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        p.prism(prof, "x", 0.0, W, segs=2)
    return meta((W, h + chh, t), "bottom-left-front on the wall face line (sits on the cornice top)",
                [("x", 0.0), ("x", W), ("z", 0.0)])


# --------------------------------------------------------------------- roof
def _roof_line(P):
    R = P["roof"]
    p = math.radians(R["pitch_deg"])
    return p, (lambda yp: R["plate_h"] + yp * math.tan(p))


def roof_slope(mb, P):
    W, _, _ = _grid(P)
    R = P["roof"]
    p, ztop = _roof_line(P)
    hs, ov, st = R["half_span"], R["overhang"], R["slab_t"]
    ns = R["subdiv_slope"]
    sp, cp = math.sin(p), math.cos(p)
    yps = [-ov + (hs + ov) * k / ns for k in range(ns + 1)]
    top = [(-yp, ztop(yp)) for yp in yps]
    e_bot = (top[0][0] - st * sp, top[0][1] - st * cp)
    r_bot = (-hs, ztop(hs) - st / cp)
    mids = [(y - st * sp, z - st * cp) for (y, z) in top[1:-1]]
    prof = [e_bot] + top + [r_bot] + list(reversed(mids))
    uv = ("planar", (1.0, 0.0, 0.0), (0.0, -cp, sp), 1.0)
    with mb.part("KO_Slate", uv) as part:
        part.prism(prof, "x", 0.0, W, segs=R["subdiv_x"])
    # half ridge roll (the mirrored back slope supplies the other half)
    r = R["ridge_r"]
    zc = ztop(hs) + 0.02
    angs = [math.radians(-55 + 145 * k / R["ridge_segments"]) for k in range(R["ridge_segments"] + 1)]
    roll = [(-hs, zc - 0.10)] + [(-hs + r * math.cos(a), zc + r * math.sin(a)) for a in angs]
    roll[-1] = (-hs, zc + r)
    with mb.part(TRIM, ("trim", "iron_painted", "x")) as part:
        part.prism(roll, "x", 0.0, W, segs=2)
    # cast-iron eaves gutter
    ye, ze = e_bot
    gw, gh = R["gutter_w"], R["gutter_h"]
    gut = [(ye - 0.03, ze - gh), (ye + gw - 0.03, ze - gh), (ye + gw, ze - gh + 0.04), (ye + gw, ze + 0.01),
           (ye - 0.03, ze + 0.01)]
    with mb.part(TRIM, ("trim", "iron_painted", "x"), bevel=P["bevel"]["small"]) as part:
        part.prism(gut, "x", 0.0, W, segs=2)
    return meta((W, ztop(hs) + r, hs + ov),
                "front eave line at the top of the wall (wall face line); slope rises towards -Y (into the building). "
                "Back slope = same module rotated 180 deg about the vertical, origin at (x+2, depth)",
                [("x", 0.0), ("x", W), ("y", -hs)], jitter=1.4)


def _gable_outline_plain(P):
    R = P["roof"]
    G = P["gable"]
    _, ztop = _roof_line(P)
    hs = R["half_span"]
    D = 2 * hs
    k0 = ztop(0.0) + G["skew_lift"]
    return [(0.0, 0.0), (D, 0.0), (D, k0), (hs, ztop(hs) + G["skew_lift"]), (0.0, k0)], k0


def gable_plain(mb, P, wall_mat):
    _, _, T = _grid(P)
    R = P["roof"]
    G = P["gable"]
    p, ztop = _roof_line(P)
    hs = R["half_span"]
    D = 2 * hs
    outline, k0 = _gable_outline_plain(P)
    with mb.part(wall_mat, ("box",)) as part:
        part.prism(outline, "y", -T, G["out"])
    L = hs / math.cos(p) + G["skew_over"]
    yb, yf = -T - G["skew_over"], G["out"] + G["skew_over"]
    cp, sp = math.cos(p), math.sin(p)
    left = frame_matrix((-G["skew_over"] * cp, 0.0, k0 - G["skew_over"] * sp), (cp, 0.0, sp), (0.0, 1.0, 0.0))
    right = frame_matrix((D + G["skew_over"] * cp, 0.0, k0 - G["skew_over"] * sp), (-cp, 0.0, sp),
                         (0.0, -1.0, 0.0))
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"], M=left) as part:
        part.box(0.0, yb, 0.0, L, yf, G["skew_h"])
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"], M=right) as part:
        part.box(0.0, -yf, 0.0, L, -yb, G["skew_h"])
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["medium"]) as part:
        part.box(-0.04, -T - 0.02, 0.0, G["kneeler_w"], yf, G["kneeler_h"] + k0)
        part.box(D - G["kneeler_w"], -T - 0.02, 0.0, D + 0.04, yf, G["kneeler_h"] + k0)
    return meta((D, ztop(hs) + G["skew_lift"] + G["skew_h"], T),
                "gable wall authored like a facade (front face +Y), X across the building depth, origin at the "
                "eave corner on top of the side wall; place with the same rotation as the side wall modules",
                [("z", 0.0)], jitter=0.6)


def gable_crowstep(mb, P, wall_mat):
    _, _, T = _grid(P)
    R = P["roof"]
    G = P["gable"]
    _, ztop = _roof_line(P)
    hs = R["half_span"]
    D = 2 * hs
    run, mg = G["crow_run"], G["crow_margin"]
    n = int(round(hs / run))
    xs = [hs * i / n for i in range(n + 1)]
    hts = [ztop(xs[i + 1]) + mg for i in range(n)]
    left = [(0.0, 0.0)]
    for i in range(n):
        left += [(xs[i], hts[i]), (xs[i + 1], hts[i])]
    right = [(D - x, z) for (x, z) in reversed(left[1:-1])] + [(D, 0.0)]
    outline = left + right
    with mb.part(wall_mat, ("box",)) as part:
        part.prism(outline, "y", -T, G["out"])
    co, chh = G["crow_cap_over"], G["crow_cap_h"]
    yb, yf = -T - co, G["out"] + co
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as part:
        for i in range(n - 1):
            part.box(xs[i] - co, yb, hts[i], xs[i + 1] + co, yf, hts[i] + chh)
            part.box(D - xs[i + 1] - co, yb, hts[i], D - xs[i] + co, yf, hts[i] + chh)
        part.box(xs[n - 1] - co, yb, hts[n - 1], D - xs[n - 1] + co, yf, hts[n - 1] + chh * 1.6)
    return meta((D, hts[-1] + chh * 1.6, T),
                "as gable_plain: facade-style gable, origin at the eave corner on top of the side wall",
                [("z", 0.0)], jitter=0.8)


def chimney_cluster(mb, P, brick_mat):
    c = P["chimney"]
    w, d, h = c["w"], c["d"], c["h"]
    with mb.part(brick_mat, ("box",), bevel=P["bevel"]["small"]) as p:
        p.box(0.0, -d, 0.0, w, 0.0, h)
    bp = c["band_proj"]
    with mb.part(TRIM, ("trim", "stone_dressed", "x"), bevel=P["bevel"]["small"]) as p:
        p.box(-bp, -d - bp, c["band_z"], w + bp, bp, c["band_z"] + c["band_h"])
        p1, p2 = c["cap1_proj"], c["cap2_proj"]
        p.box(-p1, -d - p1, h, w + p1, p1, h + c["cap1_h"])
        p.box(-p2, -d - p2, h + c["cap1_h"], w + p2, p2, h + c["cap1_h"] + c["cap2_h"])
    zt = h + c["cap1_h"] + c["cap2_h"]
    ph = c["pot_h"]
    prof = [(c["pot_r0"], zt - 0.02), (c["pot_r1"], zt + ph * 0.78), (c["pot_rim_r"], zt + ph * 0.82),
            (c["pot_rim_r"], zt + ph), (c["pot_r1"] * 0.75, zt + ph)]
    with mb.part(TRIM, ("trim", "iron_rust", "z")) as p:
        for k in range(c["pots"]):
            x = w * (k + 0.5) / c["pots"]
            p.lathe(prof, c["pot_sides"], (x, -d / 2), phase=0.3 * k)
    return meta((w, zt + ph, d), "bottom-left-front of the stack (sink the base into the roof or onto a gable apex)",
                [("z", 0.0)], jitter=1.0)
