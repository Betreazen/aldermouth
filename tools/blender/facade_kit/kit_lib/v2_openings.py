"""Вставки проёмов и обрамления набора фасадов v2 (план).

Кадр модуля — как в v1: X вдоль фасада, Z вверх, лицевая плоскость Y=0 смотрит в +Y, тело стены Y<0.
- Вставка: начало — левый нижний угол проёма в свету на лицевой плоскости. Проём [0, w] x [0, h]
  (у арочных h — до пяты, сверху стрела rise), откос — Y в [-T, 0]. Стены вокруг нет: её строит
  FacadeSurfaceBuilder. При reveal = "lining" откос (облицовку) строит вставка.
- Обрамление лежит на лицевой плоскости (Y >= 0): не заходит в откос и не мерцает с ним.
- Люк: проём в той же плоскости XZ, +Y — наружу от кровли или мостовой; поворачивает одевальщик.

Все числа — kit2_params.json (openings.<builder>, surrounds.<builder>) и строка kit2_modules.json.
Каждая функция возвращает info: метаданные для манифеста, стыки для geo.jitter и линии для vcolor.
"""
import math

from mathutils import Matrix, Vector

from .geo import arc_z_at, segmental_arc

ANCHOR_OPENING = "opening_bottom_left_on_wall_face"
ANCHOR_TOP = "opening_top_left_on_wall_face"
ANCHOR_TOP_CENTER = "opening_top_center_on_wall_face"

STONE = "stone_dressed"
WOOD = "wood_painted"
WOOD_RAW = "wood_raw"
IRON = "iron_painted"
RUST = "iron_rust"


class Kit:
    """Общие для построителей данные: материалы, полосы trim-листа, фаски."""

    def __init__(self, P: dict):
        self.P = P
        self.trim = P["trim_sheet"]["material"]
        oc = P["openings"]["common"]
        self.glass = oc["glass_material"]
        self.lining_band = oc["lining_band"]
        self.glass_off = oc["glass_offset"]
        self.gap = oc["plank_gap"]
        self.small = P["bevel"]["small"]
        self.medium = P["bevel"]["medium"]
        tex = P["texel"]
        self.sheet_m = tex["trim_sheet_m"]
        self.pad_m = tex["trim_pad_px"] / tex["px_per_m"]
        self.bands = P["trim_sheet"]["bands"]

    def span(self, band: str) -> float:
        """Наибольшая ширина грани поперёк полосы, при которой плотность по V не падает."""
        b = self.bands[band]
        return (b["v1"] - b["v0"]) * self.sheet_m - 2 * self.pad_m

    def part(self, mb, band: str, u_axis: str, **kw):
        return mb.part(self.trim, ("trim", band, u_axis), **kw)

    def depth(self, row: dict) -> float:
        g = self.P["grid"]
        return g["wall_thickness"] if row["mount"] == "wall" else g["mount_depth"][row["mount"]]


# ------------------------------------------------------------------ info
def _opening_info(P: dict, row: dict, T: float, rise: float = 0.0) -> dict:
    w, h = row["w"], row["h"]
    return {
        "family": "opening", "anchor": ANCHOR_OPENING, "mount": row["mount"],
        "size_m": [w, round(h + rise, 4), T], "opening_m": [w, h], "arch_rise_m": rise or None,
        "reveal": row["reveal"], "reveal_depth_m": T,
        "seams": [("x", 0.0), ("x", w), ("z", 0.0), ("z", h), ("y", 0.0), ("y", -T)],
        "jitter": P["openings"]["common"]["jitter"],
        "frame": {"bottom": 0.0, "top": h + rise, "x0": 0.0, "x1": w},
    }


def _surround_info(P: dict, anchor: str, frame: dict, seams: list) -> dict:
    return {"family": "surround", "anchor": anchor, "mount": "wall", "seams": [("y", 0.0)] + seams,
            "jitter": P["surrounds"]["common"]["jitter"], "frame": frame}


# ------------------------------------------------------------------ общие части
def lining(mb, k: Kit, w: float, h: float, T: float, rise: float = 0.0, segs: int = 0) -> None:
    """Облицовка откоса: односторонние грани внутрь проёма, глубина T. Над пятой — арка (rise > 0)."""
    with k.part(mb, k.lining_band, "z", closed=False) as p:
        p.poly_n([(0, 0, 0), (0, -T, 0), (0, -T, h), (0, 0, h)], (1, 0, 0))
        p.poly_n([(w, 0, 0), (w, -T, 0), (w, -T, h), (w, 0, h)], (-1, 0, 0))
    with k.part(mb, k.lining_band, "x", closed=False) as p:
        p.poly_n([(0, 0, 0), (w, 0, 0), (w, -T, 0), (0, -T, 0)], (0, 0, 1))
        if rise <= 0:
            p.poly_n([(0, 0, h), (w, 0, h), (w, -T, h), (0, -T, h)], (0, 0, -1))
            return
        arc = segmental_arc(0.0, w, h, rise, segs)
        xc, zc = _arc_center(w, h, rise)
        for (xa, za), (xb, zb) in zip(arc, arc[1:]):
            inward = (xc - (xa + xb) / 2, 0.0, zc - (za + zb) / 2)
            p.poly_n([(xa, 0, za), (xb, 0, zb), (xb, -T, zb), (xa, -T, za)], inward)


def _arc_center(w: float, z_spring: float, rise: float):
    R = (w * w / 4 + rise * rise) / (2 * rise)
    return w / 2, z_spring + rise - R


def box_frame(mb, k: Kit, x0, x1, z0, z1, y, fw, fd, band, bevel, bottom=True) -> None:
    """Коробка рамы; наружные грани прилегают к откосу и не строятся."""
    with k.part(mb, band, "z", bevel=bevel) as p:
        p.box(x0, y - fd / 2, z0, x0 + fw, y + fd / 2, z1, skip=("-x",))
        p.box(x1 - fw, y - fd / 2, z0, x1, y + fd / 2, z1, skip=("+x",))
    with k.part(mb, band, "x", bevel=bevel) as p:
        if bottom:
            p.box(x0 + fw, y - fd / 2, z0, x1 - fw, y + fd / 2, z0 + fw, skip=("-z", "-x", "+x"))
        p.box(x0 + fw, y - fd / 2, z1 - fw, x1 - fw, y + fd / 2, z1, skip=("+z", "-x", "+x"))


def strips(p, x0, x1, z0, z1, y0, y1, max_w, gap=0.0, sides=False) -> None:
    """Плоскость шире полосы trim-листа режется на доски (U вдоль Z).
    sides=True — доски-бруски; sides=False — только лицо (+Y) и тыл (-Y) с явной ориентацией:
    такую часть открывать с closed=False, иначе пересчёт нормалей развернёт одиночные грани наугад."""
    n = max(1, math.ceil((x1 - x0) / max_w - 1e-9))
    step = (x1 - x0) / n
    for i in range(n):
        xa = x0 + i * step + (gap / 2 if i else 0.0)
        xb = x0 + (i + 1) * step - (gap / 2 if i < n - 1 else 0.0)
        if sides:
            p.box(xa, y0, z0, xb, y1, z1)
            continue
        p.poly_n([(xa, y1, z0), (xb, y1, z0), (xb, y1, z1), (xa, y1, z1)], (0, 1, 0))
        p.poly_n([(xa, y0, z0), (xb, y0, z0), (xb, y0, z1), (xa, y0, z1)], (0, -1, 0))


def glass(mb, k: Kit, outline, y) -> None:
    """Стекло — одна грань в своём материале, лицом в +Y."""
    with mb.part(k.glass, ("box",), closed=False) as p:
        p.poly_n([(x, y, z) for (x, z) in outline], (0, 1, 0))


def _rect(xa, xb, za, zb):
    return [(xa, za), (xb, za), (xb, zb), (xa, zb)]


def hinge_z(at, deg):
    """Поворот вокруг вертикали (петли створки) в точке at = (x, y)."""
    return Matrix.Translation((at[0], at[1], 0.0)) @ Matrix.Rotation(math.radians(deg), 4, "Z")


def strap_hinges(mb, k: Kit, x_hinge, sign, zs, y, H, M=None, face=1.0) -> None:
    """Полосовые петли на лице створки: y — плоскость лица, sign — куда от петли идёт створка,
    face — с какой стороны лица накладка (+1 — к +Y)."""
    t = H["hinge_t"] * face
    with k.part(mb, IRON, "x", M=M) as p:
        for z in zs:
            xa, xb = sorted((x_hinge, x_hinge + sign * H["hinge_len"]))
            p.box(xa, y, z, xb, y + t, z + H["hinge_w"], skip=("-y",) if face > 0 else ("+y",))


# ------------------------------------------------------------------ окна
def _sashes(mb, k, S, ix0, ix1, iz0, iz1, y_r, nx, ny, glazed):
    sb, mr = S["sash_bar_w"], S["meeting_rail_h"]
    gbw, gbd, sd = S["glazing_bar_w"], S["glazing_bar_d"], S["sash_d"]
    mid = (iz0 + iz1) / 2
    sashes = [(iz0, mid + mr / 2, y_r - S["lower_sash_back"], S["bottom_rail_scale"]),
              (mid - mr / 2, iz1, y_r + S["upper_sash_forward"], 1.0)]
    for (za, zb, yc, bottom_scale) in sashes:
        with k.part(mb, WOOD, "z") as p:
            p.box(ix0, yc - sd / 2, za, ix0 + sb, yc + sd / 2, zb)
            p.box(ix1 - sb, yc - sd / 2, za, ix1, yc + sd / 2, zb)
            for i in range(1, nx):
                x = ix0 + sb + (ix1 - ix0 - 2 * sb) * i / nx
                p.box(x - gbw / 2, yc - gbd / 2, za + sb, x + gbw / 2, yc + gbd / 2, zb - sb, skip=("+z", "-z"))
        with k.part(mb, WOOD, "x") as p:
            p.box(ix0 + sb, yc - sd / 2, za, ix1 - sb, yc + sd / 2, za + sb * bottom_scale)
            p.box(ix0 + sb, yc - sd / 2, zb - sb, ix1 - sb, yc + sd / 2, zb)
            z_in0, z_in1 = za + sb * bottom_scale, zb - sb
            for j in range(1, ny):
                z = z_in0 + (z_in1 - z_in0) * j / ny
                p.box(ix0 + sb, yc - gbd / 2, z - gbw / 2, ix1 - sb, yc + gbd / 2, z + gbw / 2, skip=("+x", "-x"))
    if glazed:
        glass(mb, k, _rect(ix0, ix1, iz0, iz1), y_r - S["frame_d"] / 2 + k.glass_off)


def window_sash(mb, P, row):
    """Подъёмное окно: коробка, две створки с расстекловкой и стекло; open — только коробка, тёмная ниша."""
    k, S = Kit(P), P["openings"]["window_sash"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r = S["frame_w"], S["frame_y"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, S["frame_d"], WOOD, k.small)
    if not row.get("open"):
        nx, ny = row["panes"]
        _sashes(mb, k, S, fw, w - fw, fw, h - fw, y_r, nx, ny, glazed=True)
    return _opening_info(P, row, T)


def _casement_leaf(mb, k, C, lw, z0, z1, sign, M, glazed):
    """Створка в своих координатах: петля в начале, створка идёт по X в сторону sign."""
    lf, ld, gbw, lb = C["leaf_w"], C["leaf_d"], C["glazing_bar_w"], C["leaf_bottom_w"]
    xa, xb = sorted((0.0, sign * lw))
    with k.part(mb, WOOD, "z", M=M) as p:
        p.box(xa, -ld / 2, z0, xa + lf, ld / 2, z1)
        p.box(xb - lf, -ld / 2, z0, xb, ld / 2, z1)
    with k.part(mb, WOOD, "x", M=M) as p:
        p.box(xa + lf, -ld / 2, z0, xb - lf, ld / 2, z0 + lb)
        p.box(xa + lf, -ld / 2, z1 - lf, xb - lf, ld / 2, z1)
        n = C["bars_z"]
        for j in range(1, n + 1):
            z = z0 + lb + (z1 - lf - z0 - lb) * j / (n + 1)
            p.box(xa + lf, -C["glazing_bar_d"] / 2, z - gbw / 2, xb - lf, C["glazing_bar_d"] / 2, z + gbw / 2, skip=("+x", "-x"))
    if glazed:
        with mb.part(k.glass, ("box",), closed=False, M=M) as p:
            p.poly_n([(x, 0.0, z) for (x, z) in _rect(xa + lf, xb - lf, z0 + lb, z1 - lf)], (0, 1, 0))


def window_casement(mb, P, row):
    """Створное окно (окно-лаз): open — две створки распахнуты внутрь и лежат вдоль откосов, стекла нет."""
    k, C = Kit(P), P["openings"]["window_casement"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r = C["frame_w"], C["frame_y"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, C["frame_d"], WOOD, k.small)
    is_open = bool(row.get("open"))
    lw = (w - 2 * fw) / 2
    swing = C["open_deg"] if is_open else 0.0
    _casement_leaf(mb, k, C, lw, fw, h - fw, 1.0, hinge_z((fw, y_r), -swing), not is_open)
    _casement_leaf(mb, k, C, lw, fw, h - fw, -1.0, hinge_z((w - fw, y_r), swing), not is_open)
    return _opening_info(P, row, T)


def window_arched(mb, P, row):
    """Складское окно с лучковой аркой: чугунная рама с мелкой расстекловкой (как v1, без стены)."""
    k, S = Kit(P), P["openings"]["window_arched"]
    w, zs, rise, T = row["w"], row["h"], row["rise"], k.depth(row)
    segs = S["arc_segments"]
    if row["reveal"] == "lining":
        lining(mb, k, w, zs, T, rise, segs)
    y_r, fw, fd = S["frame_y"], S["frame_w"], S["frame_d"]
    inner = segmental_arc(0.0, w, zs, rise, segs)
    xc, zc = _arc_center(w, zs, rise)
    in_arc = []
    for (x, z) in inner:
        d = Vector((x - xc, z - zc)).normalized()
        in_arc.append((x - d.x * fw, z - d.y * fw))
    with k.part(mb, IRON, "z") as p:  # без фаски: у открытой грани она уводит вершину ниже проёма
        p.box(0.0, y_r - fd / 2, 0.0, fw, y_r + fd / 2, zs, skip=("-x",))
        p.box(w - fw, y_r - fd / 2, 0.0, w, y_r + fd / 2, zs, skip=("+x",))
        p.box(fw, y_r - fd / 2, 0.0, w - fw, y_r + fd / 2, fw, skip=("-z", "-x", "+x"))
    with k.part(mb, IRON, "x", bevel=k.small) as p:
        p.prism(list(inner) + list(reversed(in_arc)), "y", y_r - fd / 2, y_r + fd / 2)
    bw, bd = S["bar_w"], S["bar_d"]
    ix0, ix1 = fw, w - fw
    with k.part(mb, IRON, "z") as p:
        for i in range(1, S["bars_x"] + 1):
            x = ix0 + (ix1 - ix0) * i / (S["bars_x"] + 1)
            ztop = arc_z_at(0.0, w, zs, rise, x) - S["bar_arc_inset"]
            p.box(x - bw / 2, y_r - bd / 2, fw, x + bw / 2, y_r + bd / 2, ztop, skip=("+z", "-z"))
    with k.part(mb, IRON, "x") as p:
        for j in range(1, S["bars_z"] + 1):
            z = fw + (zs - fw) * j / (S["bars_z"] + 1)
            p.box(ix0, y_r - bd / 2, z - bw / 2, ix1, y_r + bd / 2, z + bw / 2, skip=("+x", "-x"))
    outline = [(ix0, fw), (ix1, fw), (ix1, zs)] + list(reversed(in_arc[1:-1])) + [(ix0, zs)]
    glass(mb, k, outline, y_r - fd / 2 + k.glass_off)
    return _opening_info(P, row, T, rise)


def louvre(mb, P, row):
    """Жалюзи (часовая башни): коробка и наклонные ламели; open — нижние ламели выбиты до open_clear_m (вход)."""
    k, L = Kit(P), P["openings"]["louvre"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r = L["frame_w"], L["frame_y"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, L["frame_d"], WOOD, k.small)
    t = math.radians(L["slat_tilt_deg"])
    a = Vector((math.cos(t), -math.sin(t))) * (L["slat_depth"] / 2)  # вдоль ламели: перед ниже — вода наружу
    n = Vector((math.sin(t), math.cos(t))) * (L["slat_t"] / 2)
    pitch = L["slat_pitch"]
    count = math.floor((h - 2 * fw) / pitch + 1e-6)
    z_from = L["open_clear_m"] if row.get("open") else 0.0
    with k.part(mb, WOOD, "x") as p:
        for i in range(count):
            zc = fw + pitch * (i + 0.5)
            if zc - abs(a.y) < z_from:
                continue
            c = Vector((y_r, zc))
            prof = [c - a - n, c + a - n, c + a + n, c - a + n]
            p.prism([(q.x, q.y) for q in prof], "x", fw, w - fw)
    return _opening_info(P, row, T)


# ------------------------------------------------------------------ двери
def _panel_leaf(mb, k, D, x0, x1, z0, z1, y_c):
    """Филёнчатое полотно: обвязка, средник, утопленные филёнки (досками по ширине полосы)."""
    ld, sw, mw = D["leaf_d"], D["stile_w"], D["mullion_w"]
    rb, rm, rt = D["rails_z"]
    y0, y1 = y_c - ld / 2, y_c + ld / 2
    zm = z0 + (z1 - z0) * D["rail_mid_ratio"]
    xc = (x0 + x1) / 2
    fields_z = [(z0 + rb, zm - rm / 2), (zm + rm / 2, z1 - rt)]
    with k.part(mb, WOOD, "z", bevel=k.small) as p:
        p.box(x0, y0, z0, x0 + sw, y1, z1)
        p.box(x1 - sw, y0, z0, x1, y1, z1)
        for (za, zb) in fields_z:
            p.box(xc - mw / 2, y0, za, xc + mw / 2, y1, zb, skip=("-z", "+z"))
    with k.part(mb, WOOD, "x", bevel=k.small) as p:
        for (za, zb) in ((z0, z0 + rb), (zm - rm / 2, zm + rm / 2), (z1 - rt, z1)):
            p.box(x0 + sw, y0, za, x1 - sw, y1, zb, skip=("-x", "+x"))
    r = D["panel_recess"]
    with k.part(mb, WOOD, "z", closed=False) as p:
        for (xa, xb) in ((x0 + sw, xc - mw / 2), (xc + mw / 2, x1 - sw)):
            for (za, zb) in fields_z:
                strips(p, xa, xb, za, zb, y0 + r, y1 - r, k.span(WOOD))


def door_panel(mb, P, row):
    """Филёнчатая дверь с фрамугой: свет фрамуги — отдельная поверхность (стекло)."""
    k, D = Kit(P), P["openings"]["door_panel"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r = D["frame_w"], D["frame_y"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, D["frame_d"], WOOD, k.small, bottom=False)
    leaf_top = h - fw - D["fanlight_h"] - D["transom_h"]
    _panel_leaf(mb, k, D, fw, w - fw, 0.0, leaf_top, y_r)
    gz0 = leaf_top + D["transom_h"]
    with k.part(mb, WOOD, "x", bevel=k.small) as p:
        p.box(fw, y_r - D["frame_d"] / 2, leaf_top, w - fw, y_r + D["frame_d"] / 2, gz0, skip=("-x", "+x"))
    bw = D["bar_w"]
    with k.part(mb, WOOD, "z") as p:
        n = D["fanlight_bars"]
        for i in range(1, n + 1):
            x = fw + (w - 2 * fw) * i / (n + 1)
            p.box(x - bw / 2, y_r - bw, gz0, x + bw / 2, y_r + bw / 2, h - fw, skip=("+z", "-z"))
    glass(mb, k, _rect(fw, w - fw, gz0, h - fw), y_r - bw + k.glass_off)
    return _opening_info(P, row, T)


def door_double(mb, P, row):
    """Двустворчатая филёнчатая дверь."""
    k, D = Kit(P), P["openings"]["door_double"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r, g = D["frame_w"], D["frame_y"], D["meeting_gap"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, D["frame_d"], WOOD, k.small, bottom=False)
    _panel_leaf(mb, k, D, fw, w / 2 - g / 2, 0.0, h - fw, y_r)
    _panel_leaf(mb, k, D, w / 2 + g / 2, w - fw, 0.0, h - fw, y_r)
    return _opening_info(P, row, T)


def door_plank(mb, P, row):
    """Дощатая дверь на полосовых петлях."""
    k, D = Kit(P), P["openings"]["door_plank"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r, ld = D["frame_w"], D["frame_y"], D["leaf_d"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, D["frame_d"], WOOD, k.small, bottom=False)
    with k.part(mb, WOOD_RAW, "z") as p:
        strips(p, fw, w - fw, 0.0, h - fw, y_r - ld / 2, y_r + ld / 2, k.span(WOOD_RAW), k.gap, sides=True)
    zb, zt = D["hinges_z"]
    strap_hinges(mb, k, fw, 1.0, (zb, h - fw - zt), y_r + ld / 2, D)
    return _opening_info(P, row, T)


def _glazed_leaf(mb, k, D, x0, x1, z0, z1, y_c, panes):
    ld, sw = D["leaf_d"], D["stile_w"]
    y0, y1 = y_c - ld / 2, y_c + ld / 2
    zk0, zk1 = z0 + D["rail_bottom"], z0 + D["kick_h"]
    zg0, zg1 = zk1 + D["rail_kick"], z1 - D["rail_top"]
    with k.part(mb, WOOD, "z", bevel=k.small) as p:
        p.box(x0, y0, z0, x0 + sw, y1, z1)
        p.box(x1 - sw, y0, z0, x1, y1, z1)
    with k.part(mb, WOOD, "x", bevel=k.small) as p:
        for (za, zb) in ((z0, zk0), (zk1, zg0), (zg1, z1)):
            p.box(x0 + sw, y0, za, x1 - sw, y1, zb, skip=("-x", "+x"))
    r = D["panel_recess"]
    with k.part(mb, WOOD, "z", closed=False) as p:
        strips(p, x0 + sw, x1 - sw, zk0, zk1, y0 + r, y1 - r, k.span(WOOD))
    nx, ny = panes
    gbw, gbd = D["glazing_bar_w"], D["glazing_bar_d"]
    ix0, ix1 = x0 + sw, x1 - sw
    with k.part(mb, WOOD, "z") as p:
        for i in range(1, nx):
            x = ix0 + (ix1 - ix0) * i / nx
            p.box(x - gbw / 2, y_c - gbd / 2, zg0, x + gbw / 2, y_c + gbd / 2, zg1, skip=("+z", "-z"))
    with k.part(mb, WOOD, "x") as p:
        for j in range(1, ny):
            z = zg0 + (zg1 - zg0) * j / ny
            p.box(ix0, y_c - gbd / 2, z - gbw / 2, ix1, y_c + gbd / 2, z + gbw / 2, skip=("+x", "-x"))
    glass(mb, k, _rect(ix0, ix1, zg0, zg1), y_c - gbd / 2 + k.glass_off)


def door_balcony(mb, P, row):
    """Балконная (французская) дверь: две остеклённые створки с нижней филёнкой."""
    k, D = Kit(P), P["openings"]["door_balcony"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw, y_r, g = D["frame_w"], D["frame_y"], D["meeting_gap"]
    box_frame(mb, k, 0.0, w, 0.0, h, y_r, fw, D["frame_d"], WOOD, k.small, bottom=False)
    _glazed_leaf(mb, k, D, fw, w / 2 - g / 2, 0.0, h - fw, y_r, D["panes"])
    _glazed_leaf(mb, k, D, w / 2 + g / 2, w - fw, 0.0, h - fw, y_r, D["panes"])
    return _opening_info(P, row, T)


def _guard_stones(mb, k, G, w):
    gr, gh = G["guard_r"], G["guard_h"]
    prof = [(gr * r, gh * z) for r, z in G["guard_profile"]]
    ox, oy = G["guard_offset_m"]
    with k.part(mb, STONE, "z") as p:
        for x in (-ox, w + ox):
            p.lathe(prof, G["guard_sides"], (x, oy))


def cart_door(mb, P, row):
    """Ворота со створками: доски, нащельные бруски, Z-раскос, полосовые петли, отбойные тумбы."""
    k, D = Kit(P), P["openings"]["cart_door"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    y_r, ld, mg, gg = D["leaf_y"], D["leaf_d"], D["meeting_gap"], D["ground_gap"]
    leaves = [(0.0, w / 2 - mg / 2), (w / 2 + mg / 2, w)]
    with k.part(mb, WOOD_RAW, "z") as p:
        for (a, b) in leaves:
            strips(p, a, b, gg, h - gg, y_r - ld / 2, y_r + ld / 2, k.span(WOOD_RAW), k.gap, sides=True)
    rw, rd = D["rail_w"], D["rail_d"]
    yf = y_r + ld / 2
    rb, rt = D["rails_z"]
    rails = (rb, h - rt)
    inset = D["brace_inset"]
    with k.part(mb, WOOD_RAW, "x", bevel=k.small) as p:
        for (a, b) in leaves:
            for z in rails:
                p.box(a, yf, z, b, yf + rd, z + rw, skip=("-y",))
    for i, (a, b) in enumerate(leaves):
        lo = Vector((a + inset, rails[0] + rw)) if i == 0 else Vector((b - inset, rails[0] + rw))
        hi = Vector((b - inset, rails[1])) if i == 0 else Vector((a + inset, rails[1]))
        d = hi - lo
        M = Matrix.Translation((lo.x, yf, lo.y)) @ Matrix.Rotation(-math.atan2(d.y, d.x), 4, "Y")
        with k.part(mb, WOOD_RAW, "x", bevel=k.small, M=M) as p:
            p.box(0.0, 0.0, -rw / 2, d.length, rd, rw / 2, skip=("-y",))
    for (a, b), sign in zip(leaves, (1.0, -1.0)):
        x_h = a if sign > 0 else b
        strap_hinges(mb, k, x_h, sign, [z + (rw - D["hinge_w"]) / 2 for z in rails], yf + rd, D)
    _guard_stones(mb, k, P["openings"]["gate_open"], w)
    return _opening_info(P, row, T)


def gate_open(mb, P, row):
    """Проём без створок: облицовка откоса и отбойные тумбы у наружных углов."""
    k, G = Kit(P), P["openings"]["gate_open"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    _guard_stones(mb, k, G, w)
    return _opening_info(P, row, T)


def loading(mb, P, row):
    """Погрузочный проём: дощатые створки распахнуты наружу и лежат на лице стены по бокам проёма."""
    k, D = Kit(P), P["openings"]["loading"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    ld, hg, lw = D["leaf_d"], D["hinge_gap"], w / 2
    zb, zt = D["hinges_z"]
    for x_h, sign, swing in ((0.0, 1.0, D["open_deg"]), (w, -1.0, -D["open_deg"])):
        # в своих координатах створка закрыта: в плоскости проёма, за лицом стены
        M = hinge_z((x_h, 0.0), swing)
        xa, xb = sorted((0.0, sign * lw))
        with k.part(mb, WOOD_RAW, "z", M=M) as p:
            strips(p, xa, xb, 0.0, h, -ld - hg, -hg, k.span(WOOD_RAW), k.gap, sides=True)
        strap_hinges(mb, k, 0.0, sign, (zb, h - zt), -ld - hg, D, M=M, face=-1.0)
    return _opening_info(P, row, T)


def crawl_grate(mb, P, row):
    """Лаз (сток): чугунная рама, решётка откинута на петлях левого края и лежит на стене слева."""
    k, C = Kit(P), P["openings"]["crawl_grate"]
    w, h, T = row["w"], row["h"], k.depth(row)
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    fw = C["frame_w"]
    box_frame(mb, k, 0.0, w, 0.0, h, C["frame_y"], fw, C["frame_d"], RUST, 0.0)
    gd, bw, hg, bi = C["grate_d"], C["bar_w"], C["hinge_gap"], C["bar_inset"]
    M = hinge_z((0.0, 0.0), C["open_deg"])
    with k.part(mb, RUST, "z", M=M) as p:
        p.box(0.0, -gd - hg, 0.0, bw, -hg, h)
        p.box(w - bw, -gd - hg, 0.0, w, -hg, h)
        for i in range(1, C["bars_x"] + 1):
            x = bw + (w - 2 * bw) * i / (C["bars_x"] + 1)
            p.box(x - bw / 2, -gd - hg + bi, bw, x + bw / 2, -hg - bi, h - bw, skip=("+z", "-z"))
    with k.part(mb, RUST, "x", M=M) as p:
        for z0 in (0.0, h - bw):
            p.box(bw, -gd - hg, z0, w - bw, -hg, z0 + bw, skip=("-x", "+x"))
        for j in range(1, C["bars_z"] + 1):
            z = h * j / (C["bars_z"] + 1)
            p.box(bw, -gd - hg + bi, z - bw / 2, w - bw, -hg - bi, z + bw / 2, skip=("-x", "+x"))
    return _opening_info(P, row, T)


def hatch_frame(mb, P, row):
    """Люк: обвязка вокруг проёма и открытая крышка. roof — крышка откинута на верхней петле,
    ground — две створки распахнуты и лежат на мостовой."""
    k, H = Kit(P), P["openings"]["hatch_frame"]
    w, h, T, mount = row["w"], row["h"], k.depth(row), row["mount"]
    if row["reveal"] == "lining":
        lining(mb, k, w, h, T)
    ct = H["curb_t"]
    top = max(H["curb_h"][mount], H["rim_t"])
    band = WOOD_RAW if mount == "roof" else RUST
    with k.part(mb, band, "z", bevel=k.small) as p:
        p.box(-ct, 0.0, -ct, 0.0, top, h + ct, skip=("-y",))
        p.box(w, 0.0, -ct, w + ct, top, h + ct, skip=("-y",))
    with k.part(mb, band, "x", bevel=k.small) as p:
        p.box(0.0, 0.0, -ct, w, top, 0.0, skip=("-y", "-x", "+x"))
        p.box(0.0, 0.0, h, w, top, h + ct, skip=("-y", "-x", "+x"))
    ld, deg = H["lid_d"], H["lid_open_deg"][mount]
    if mount == "roof":
        M = Matrix.Translation((0.0, top, h + ct)) @ Matrix.Rotation(math.radians(deg), 4, "X")
        with k.part(mb, WOOD_RAW, "z", M=M) as p:
            strips(p, -ct, w + ct, -(h + 2 * ct), 0.0, 0.0, ld, k.span(WOOD_RAW), k.gap, sides=True)
    else:
        for x_h, sign, swing in ((0.0, 1.0, deg), (w, -1.0, -deg)):
            xa, xb = sorted((0.0, sign * w / 2))
            with k.part(mb, WOOD_RAW, "z", M=hinge_z((x_h, top), swing)) as p:
                strips(p, xa, xb, 0.0, h, -ld, 0.0, k.span(WOOD_RAW), k.gap, sides=True)
    return _opening_info(P, row, T)


def _voussoirs(mb, k, inner, outer, y0, y1, band):
    """Клинчатые камни/кирпичи арки: лицо, внутренняя и наружная кромки, торцы у пят."""
    with k.part(mb, band, "x", closed=False) as p:
        for i in range(len(inner) - 1):
            (ia, ib), (oa, ob) = (inner[i], inner[i + 1]), (outer[i], outer[i + 1])
            p.poly_n([(ia[0], y1, ia[1]), (ib[0], y1, ib[1]), (ob[0], y1, ob[1]), (oa[0], y1, oa[1])], (0, 1, 0))
            mid_i = Vector(((ia[0] + ib[0]) / 2, (ia[1] + ib[1]) / 2))
            mid_o = Vector(((oa[0] + ob[0]) / 2, (oa[1] + ob[1]) / 2))
            out = mid_o - mid_i
            p.poly_n([(ia[0], y0, ia[1]), (ib[0], y0, ib[1]), (ib[0], y1, ib[1]), (ia[0], y1, ia[1])], (-out.x, 0, -out.y))
            p.poly_n([(oa[0], y0, oa[1]), (ob[0], y0, ob[1]), (ob[0], y1, ob[1]), (oa[0], y1, oa[1])], (out.x, 0, out.y))
        for (a, o) in ((inner[0], outer[0]), (inner[-1], outer[-1])):
            p.poly_n([(a[0], y0, a[1]), (o[0], y0, o[1]), (o[0], y1, o[1]), (a[0], y1, a[1])], (0, 0, -1))


def _offset_arc(arc, xc, zc, dist):
    out = []
    for (x, z) in arc:
        d = Vector((x - xc, z - zc)).normalized()
        out.append((x + d.x * dist, z + d.y * dist))
    return out


def arcade_arch(mb, P, row):
    """Арка аркады (обрамление без заполнения): облицовка откоса по арке, архивольт, импосты, замковый камень."""
    k, A = Kit(P), P["openings"]["arcade_arch"]
    w, zs, rise, T = row["w"], row["h"], row["rise"], k.depth(row)
    segs = A["arc_segments"]
    if row["reveal"] == "lining":
        lining(mb, k, w, zs, T, rise, segs)
    inner = segmental_arc(0.0, w, zs, rise, segs)
    xc, zc = _arc_center(w, zs, rise)
    _voussoirs(mb, k, inner, _offset_arc(inner, xc, zc, A["ring_h"]), 0.0, A["ring_proj"], STONE)
    ih, ip, ie = A["impost_h"], A["impost_proj"], A["impost_ext"]
    with k.part(mb, STONE, "x") as p:
        p.box(-ie - A["ring_h"], 0.0, zs - ih, 0.0, ip, zs, skip=("-y", "+x"))
        p.box(w, 0.0, zs - ih, w + ie + A["ring_h"], ip, zs, skip=("-y", "-x"))
    _keystone(mb, k, w / 2, zs + rise, A["keystone_w"], A["keystone_h"], A["keystone_proj"], A["keystone_w"] * A["keystone_bottom_ratio"], 0.0)
    return _opening_info(P, row, T, rise)


# ------------------------------------------------------------------ обрамления
def _keystone(mb, k, xc, z, w_top, h, proj, w_bottom, dip):
    with k.part(mb, STONE, "z", bevel=k.medium) as p:
        prof = [(xc - w_bottom / 2, z - dip), (xc + w_bottom / 2, z - dip), (xc + w_top / 2, z + h), (xc - w_top / 2, z + h)]
        p.prism(prof, "y", 0.0, proj)


def _top_frame(w):
    return {"bottom": None, "top": 0.0, "x0": 0.0, "x1": w}


def lintel_stone(mb, P, row):
    """Каменная перемычка над проёмом; начало — левый верхний угол проёма."""
    k, L = Kit(P), P["surrounds"]["lintel_stone"]
    w = row["w"]
    with k.part(mb, STONE, "x", bevel=k.medium) as p:
        p.box(-L["ext"], 0.0, 0.0, w + L["ext"], L["proj"], L["h"], skip=("-y",))
    return _surround_info(P, ANCHOR_TOP, _top_frame(w), [("z", 0.0)])


def lintel_brick_arch(mb, P, row):
    """Кирпичная лучковая арка над проёмом (материал кирпича, мировая проекция); пяты — в верхних углах проёма."""
    k, L = Kit(P), P["surrounds"]["lintel_brick_arch"]
    w = row["w"]
    rise = w * L["rise_ratio"]
    inner = segmental_arc(0.0, w, 0.0, rise, L["arc_segments"])
    xc, zc = _arc_center(w, 0.0, rise)
    ring = list(inner) + list(reversed(_offset_arc(inner, xc, zc, L["ring_h"])))
    with mb.part(L["material"], ("box",), bevel=k.small) as p:
        p.prism(ring, "y", 0.0, L["proj"])
    return _surround_info(P, ANCHOR_TOP, _top_frame(w), [])


def sill_stone(mb, P, row):
    """Каменный подоконник: верх на линии низа проёма, скат наружу; начало — левый нижний угол проёма."""
    return _sill(mb, P, row, P["surrounds"]["sill_stone"])


def sill_flat(mb, P, row):
    """Плоский подоконник для граней линии взгляда (вынос ≤ 0,05)."""
    return _sill(mb, P, row, P["surrounds"]["sill_flat"])


def _sill(mb, P, row, S):
    k = Kit(P)
    w = row["w"]
    prof = [(0.0, -S["h"]), (S["proj"], -S["h"]), (S["proj"], -S["slope"]), (0.0, 0.0)]
    with k.part(mb, STONE, "x", bevel=k.small) as p:
        p.prism(prof, "x", -S["ext"], w + S["ext"])
    return _surround_info(P, ANCHOR_OPENING, {"bottom": 0.0, "top": None, "x0": 0.0, "x1": w}, [("z", 0.0)])


def surround_stone(mb, P, row):
    """Каменный наличник: косяки и верх вокруг проёма w x h; начало — левый нижний угол проёма."""
    k, S = Kit(P), P["surrounds"]["surround_stone"]
    w, h, sw, pr = row["w"], row["h"], S["w"], S["proj"]
    with k.part(mb, STONE, "z", bevel=k.medium) as p:
        p.box(-sw, 0.0, 0.0, 0.0, pr, h, skip=("-y",))
        p.box(w, 0.0, 0.0, w + sw, pr, h, skip=("-y",))
    with k.part(mb, STONE, "x", bevel=k.medium) as p:
        p.box(-sw, 0.0, h, w + sw, pr, h + sw, skip=("-y",))
    frame = {"bottom": 0.0, "top": h, "x0": 0.0, "x1": w}
    return _surround_info(P, ANCHOR_OPENING, frame, [("x", 0.0), ("x", w), ("z", h)])


def hood_mould(mb, P, row):
    """Слезник (профильный карниз над проёмом); начало — левый верхний угол проёма."""
    k, S = Kit(P), P["surrounds"]["hood_mould"]
    w = row["w"]
    with k.part(mb, STONE, "x", bevel=k.small) as p:
        p.prism([tuple(q) for q in S["profile"]], "x", -S["ext"], w + S["ext"])
    return _surround_info(P, ANCHOR_TOP, _top_frame(w), [("z", 0.0)])


def keystone(mb, P, row):
    """Замковый камень; начало — середина верха проёма."""
    k, S = Kit(P), P["surrounds"]["keystone"]
    _keystone(mb, k, 0.0, 0.0, S["w"], S["h"], S["proj"], S["w"] * S["bottom_ratio"], S["dip"])
    return _surround_info(P, ANCHOR_TOP_CENTER, {"bottom": None, "top": 0.0, "x0": None, "x1": None}, [])


BUILDERS = {
    "window_sash": window_sash, "window_casement": window_casement, "window_arched": window_arched,
    "louvre": louvre, "door_panel": door_panel, "door_double": door_double, "door_plank": door_plank,
    "door_balcony": door_balcony, "cart_door": cart_door, "gate_open": gate_open, "loading": loading,
    "crawl_grate": crawl_grate, "hatch_frame": hatch_frame, "arcade_arch": arcade_arch,
    "lintel_stone": lintel_stone, "lintel_brick_arch": lintel_brick_arch, "sill_stone": sill_stone, "sill_flat": sill_flat,
    "surround_stone": surround_stone, "hood_mould": hood_mould, "keystone": keystone,
}
