"""Погонные детали, углы, ярусы и кровельная мелочь набора фасадов v2 (план).

Кадр — как у вставок (v2_openings): X вдоль фасада, Z вверх, лицо стены Y=0 смотрит в +Y, тело стены Y<0.
- Погонная деталь: профиль (y, z) из kit2_params.json -> trims.profiles, вытянутый по X на run м. Торцы X=0 и
  X=run — плоскости стыка: неровность их не двигает, следующий прогон встаёт без щели.
- Угол — «фасад + левый торец» (как v1): фасад вдоль +X, торец наружного угла — плоскость X=0 лицом в -X
  (идёт в -Y), торец внутреннего — X=0 лицом в +X (идёт в +Y). Две половины профиля с усовкой по диагонали;
  каждая доходит по своей грани до ноги corner_leg_m, где совпадает с сечением прогона. Одевальщик ставит
  прогоны грани от ноги угла.
- Ярус (руст угла, пилястра, колонна): высота stack_h_m, низ на Z=0; ярусы ставятся столбиком.
Все числа — kit2_params.json (trims, roof_parts, surrounds.rust_voussoir), строка — kit2_modules.json.
"""
import math

from .v2_openings import ANCHOR_TOP, Kit, _surround_info, _top_frame

ANCHOR_RUN = "run_start_on_wall_face"
ANCHOR_CORNER = "corner_on_wall_face"
ANCHOR_STACK = "stack_bottom"
ANCHOR_RIDGE = "run_start_on_ridge"
ANCHOR_ROOF = "roof_bottom_left_front"


def part_info(family: str, anchor: str, seams: list, jitter: float, frame: dict, mount: str = "wall", **extra) -> dict:
    """Метаданные детали для build_kit2 (манифест, неровность, вершинный цвет)."""
    return dict(family=family, anchor=anchor, mount=mount, seams=seams, jitter=jitter, frame=frame, **extra)


def spec_part(mb, k: Kit, spec: dict, u_axis: str, **kw):
    """Часть в полосе trim-листа (spec.band, U по u_axis) или в материале с мировой проекцией (spec.material)."""
    if "band" in spec:
        return k.part(mb, spec["band"], u_axis, **kw)
    return mb.part(spec["material"], ("box",), **kw)


def _pts(raw) -> list:
    return [tuple(q) for q in raw]


def half_lathe(p, profile, segs: int, y_axis: float, back: float, caps: bool = False) -> None:
    """Полутело вращения у стены: ось на Y=y_axis вдоль Z, полукруг в +Y, тыл — плоскость Y=y_axis-back.
    profile — (радиус, z) снизу вверх; грани обходятся наружу без пересчёта нормалей (часть closed=False)."""
    rings = []
    for r, z in profile:
        ring = [(r * math.cos(math.pi * i / segs), y_axis + r * math.sin(math.pi * i / segs), z) for i in range(segs + 1)]
        rings.append(ring + [(-r, y_axis - back, z), (r, y_axis - back, z)])
    for a, b in zip(rings, rings[1:]):
        n = len(a)
        for i in range(n):
            j = (i + 1) % n
            p.poly([a[i], a[j], b[j], b[i]])
    if caps:
        p.poly(list(reversed(rings[0])))
        p.poly(list(rings[-1]))


# ------------------------------------------------------------------ погонные и углы
def _profile_seams(spec: dict, pts: list) -> list:
    return [("z", max(z for _, z in pts))] if spec["flat_top"] else []


def profile_run(mb, P: dict, row: dict) -> dict:
    """Погонная деталь: профиль по X на run м и повторяющиеся детали (модульоны, сухарики, кронштейны)."""
    k, T = Kit(P), P["trims"]
    spec = T["profiles"][row["profile"]]
    pts = _pts(spec["pts"])
    L = row["run"]
    with spec_part(mb, k, spec, "x") as p:
        p.prism(pts, "x", 0.0, L, segs=max(1, round(L * spec["segs_per_m"])))
    for ex in spec["extras"]:
        with spec_part(mb, k, spec, "y") as p:
            for i in range(round(L / ex["pitch"])):
                xc = (i + 0.5) * ex["pitch"]
                p.prism(_pts(ex["pts"]), "x", xc - ex["w"] / 2, xc + ex["w"] / 2)
    seams = [("x", 0.0), ("x", float(L))] + _profile_seams(spec, pts)
    return part_info("trim", ANCHOR_RUN, seams, T["common"]["jitter"], dict(spec["lines"]),
                     run_m=L, style_material=spec["style_material"])


def profile_corner(mb, P: dict, row: dict) -> dict:
    """Угол погонной детали: две половины профиля с усовкой; нога — дальняя точка профиля вдоль грани + запас."""
    k, T = Kit(P), P["trims"]
    spec = T["profiles"][row["profile"]]
    pts = _pts(spec["pts"])
    pad = T["common"]["corner_pad_m"]
    if row["corner"] == "out":
        leg = -min(y for y, _ in pts) + pad
        side, side_a0 = [(-y, z) for y, z in pts], -leg
        front_end, side_end = (lambda y, z: -y), (lambda u, w: -u)
    else:
        leg = max(y for y, _ in pts) + pad
        side, side_a0 = list(pts), leg
        front_end, side_end = (lambda y, z: y), (lambda u, w: u)
    with spec_part(mb, k, spec, "x") as p:
        p.prism(pts, "x", leg, None, end_fn=front_end)
    with spec_part(mb, k, spec, "y") as p:
        p.prism(side, "y", side_a0, None, end_fn=side_end)
    # неровность ноль: вершины усовки двух половин должны остаться общими
    seams = [("x", leg), ("y", side_a0)] + _profile_seams(spec, pts)
    return part_info("corner", ANCHOR_CORNER, seams, 0.0, dict(spec["lines"]),
                     corner_leg_m=leg, style_material=spec["style_material"])


# ------------------------------------------------------------------ ярусы
def _stack_info(P: dict, anchor: str, H: float, frame: dict) -> dict:
    return part_info("stack", anchor, [("z", 0.0), ("z", H)], P["trims"]["common"]["stack_jitter"], frame, stack_h_m=H)


def quoin_course(mb, P: dict, row: dict) -> dict:
    """Ярус руста угла: course_a — длинная сторона по фасаду, course_b — по торцу (чередуются)."""
    k, Q = Kit(P), P["trims"]["quoin"]
    H = Q["course_h"]
    first = row["tier"] == "course_a"
    with k.part(mb, Q["band"], "x", bevel=P["bevel"]["chunky"]) as p:
        if row["corner"] == "out":
            lf, ls = (Q["long"], Q["short"]) if first else (Q["short"], Q["long"])
            p.box(-Q["proj"], -ls, 0.0, lf, Q["proj"], H)
        else:
            la, lb = (Q["inner_long"], Q["inner_short"]) if first else (Q["inner_short"], Q["inner_long"])
            ip, b = Q["inner_proj"], Q["inner_back"]
            p.prism([(-b, -b), (la, -b), (la, ip), (ip, ip), (ip, lb), (-b, lb)], "z", 0.0, H)
    return _stack_info(P, ANCHOR_CORNER, H, {})


def pilaster(mb, P: dict, row: dict) -> dict:
    """Ярус угловой пилястры: база, ствол (фаски только по вертикали — стыки ярусов не видны), капитель."""
    k, C = Kit(P), P["trims"]["pilaster"]
    w, pp = C["w"], C["proj"]

    def wrap(p, proj, z0, z1):
        grow = proj - pp
        p.box(-proj, -w - grow, z0, w + grow, proj, z1)

    tier = row["tier"]
    if tier == "shaft":
        H = C["shaft_h"]
        with k.part(mb, C["band"], "z", bevel=P["bevel"]["chunky"], closed=False) as p:
            p.box(-pp, -w, 0.0, w, pp, H, skip=("+z", "-z"))
        return _stack_info(P, ANCHOR_CORNER, H, {})
    with k.part(mb, C["band"], "x", bevel=P["bevel"]["chunky"]) as p:
        if tier == "base":
            H = C["base_h"]
            wrap(p, C["base_proj"], 0.0, H)
        else:
            H = C["cap_h"]
            zs = H * C["cap_split"]
            wrap(p, C["cap_proj"], 0.0, zs)
            wrap(p, C["cap_proj"] * C["cap_top_ratio"], zs, H)
    return _stack_info(P, ANCHOR_CORNER, H, {"ground": 0.0} if tier == "base" else {})


def column_iron(mb, P: dict, row: dict) -> dict:
    """Ярус чугунной колонны: отдельная (ось на offset_y) или пристенная полуколонна (ось на лице стены)."""
    k, C = Kit(P), P["trims"]["column_iron"]
    t = C["tiers"][row["tier"]]
    H, half = t["h"], row["half"]
    yc = 0.0 if half else C["offset_y"]
    prof = _pts(t["lathe"])
    with k.part(mb, C["band"], "z", closed=False) as p:
        if half:
            half_lathe(p, prof, C["sides"] // 2, yc, C["half_back"])
        else:
            p.lathe(prof, C["sides"], (0.0, yc), caps=False)
    blocks = [(t[key], z) for key, z in (("plinth", 0.0), ("abacus", None)) if key in t]
    if blocks:
        with k.part(mb, C["band"], "x", bevel=P["bevel"]["small"]) as p:
            for (bw, bh), z0 in blocks:
                z0 = H - bh if z0 is None else z0
                y0 = -C["half_back"] if half else yc - bw / 2
                p.box(-bw / 2, y0, z0, bw / 2, yc + bw / 2, z0 + bh)
    return _stack_info(P, ANCHOR_STACK, H, {"ground": 0.0} if row["tier"] == "base" else {})


# ------------------------------------------------------------------ обрамление: рустованная перемычка
def rust_voussoir(mb, P: dict, row: dict) -> dict:
    """Клинчатая перемычка из рустованных камней над проёмом w; начало — левый верхний угол проёма."""
    S = P["surrounds"]["rust_voussoir"]
    w, h, drop, g = row["w"], S["h"], S["fan_drop"], S["gap"] / 2
    span = w + 2 * S["ext"]
    n = max(1, round(span / S["stone_w"]))
    n += 1 - n % 2  # нечётное: средний клин — замок
    xs = [-S["ext"] + span * i / n for i in range(n + 1)]
    cx = w / 2

    def ray_x(x_bottom, z):
        return cx + (x_bottom - cx) * (drop + z) / drop

    with mb.part(S["material"], ("box",)) as p:
        for i in range(n):
            xa, xb = xs[i] + g, xs[i + 1] - g
            zt = h + (S["key_rise"] if i == n // 2 else 0.0)
            p.prism([(xa, 0.0), (xb, 0.0), (ray_x(xb, zt), zt), (ray_x(xa, zt), zt)], "y", 0.0, S["proj"])
    return _surround_info(P, ANCHOR_TOP, _top_frame(w), [("z", 0.0)])


# ------------------------------------------------------------------ кровля
def roll_cap(mb, P: dict, row: dict) -> dict:
    """Свинцовый валик конька или ребра: ось вдоль X на center_z над линией, длина run."""
    k, R = Kit(P), P["roof_parts"]["roll_cap"][row["kind"]]
    L = row["run"]
    with k.part(mb, R["band"], "x") as p:
        p.lathe([(R["r"], 0.0), (R["r"], float(L))], R["sides"], (0.0, R["center_z"]), axis="x")
    return part_info("roof", ANCHOR_RIDGE, [("x", 0.0), ("x", float(L))], P["trims"]["common"]["jitter"], {},
                     mount="roof", run_m=L)


def block(mb, P: dict, row: dict) -> dict:
    """Каменный блок (пята фронтона, плита ступени); привязка — поле anchor строки."""
    k, B = Kit(P), P["roof_parts"]["block"][row["kind"]]
    with k.part(mb, B["band"], B["u_axis"], bevel=P["bevel"][B["bevel"]]) as p:
        p.box(*B["box"])
    return part_info("roof", row["anchor"], [("z", 0.0)], P["trims"]["common"]["jitter"], {}, mount="wall")


def chimney(mb, P: dict, row: dict) -> dict:
    """Труба: ствол закопчённого кирпича, пояс и двойной напуск, горшки; начало — левый передний нижний угол."""
    k, C = Kit(P), P["roof_parts"]["chimney"]
    w, d, h = row["w"], C["d"], C["h"]
    small = P["bevel"]["small"]
    with mb.part(C["material"], ("box",), bevel=small) as p:
        p.box(0.0, -d, 0.0, w, 0.0, h)
    c1, c2 = h + C["cap1_h"], h + C["cap1_h"] + C["cap2_h"]
    with k.part(mb, C["band"], "x", bevel=small) as p:
        for z0, z1, o in ((C["band_z"], C["band_z"] + C["band_h"], C["band_proj"]), (h, c1, C["cap1_proj"]),
                          (c1, c2, C["cap2_proj"])):
            p.box(-o, -d - o, z0, w + o, o, z1)
    pot = [(r, c2 + z) for r, z in C["pot_lathe"]]
    with k.part(mb, C["pot_band"], "z") as p:
        for i in range(row["pots"]):
            p.lathe(pot, C["pot_sides"], (w * (i + 0.5) / row["pots"], -d / 2))
    return part_info("roof", ANCHOR_ROOF, [("z", 0.0)], P["trims"]["common"]["jitter"], {}, mount="roof")


BUILDERS = {
    "profile_run": profile_run, "profile_corner": profile_corner, "quoin_course": quoin_course,
    "pilaster": pilaster, "column_iron": column_iron, "rust_voussoir": rust_voussoir,
    "roll_cap": roll_cap, "block": block, "chimney": chimney,
}
