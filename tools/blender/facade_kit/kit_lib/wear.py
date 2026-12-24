"""Слой износа набора фасадов v2 (план): карта крупной вариации, грязь, атлас декалей.

Всё процедурно, без источников и чужих изображений. Параметры — kit2_params.json → wear;
в коде только имена полей. Массивы — строки сверху вниз (как читает tools/art/art_check.py),
значения 0..1 (цвет — sRGB). Запись файлов — build(), запуск — run_locked.sh textures2.
"""
import json
import math
import os

import numpy as np

from kit_lib import decal_shapes, noise
from kit_lib.fields import aniso_noise, blur, lab_color, noise_rect, normal_from_height, smoothstep

KIT2_PARAMS = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "kit2_params.json"))


class Params:
    """Словарь параметров только для чтения: нет поля — KeyError с путём до поля."""

    def __init__(self, data: dict, path: str):
        self._d, self._path = data, path

    def __getitem__(self, key: str):
        path = "%s.%s" % (self._path, key) if self._path else key
        if key not in self._d:
            raise KeyError("нет поля %s в kit2_params.json" % path)
        v = self._d[key]
        return Params(v, path) if isinstance(v, dict) else v

    def items(self):
        return [(k, self[k]) for k in self._d if not k.startswith("_")]


def load_wear_params(path: str = KIT2_PARAMS) -> Params:
    with open(path, encoding="utf-8") as f:
        return Params(json.load(f), "")["wear"]


# --- карта крупной вариации --------------------------------------------------------------------

def macro_map(M: Params) -> np.ndarray:
    """RGBA [px, px, 4] 0..1 п. 2: R — пятна, G — различие зданий, B — потёки, A — маска износа."""
    n = M["px"]
    ppm = n / M["tile_m"]
    R, G, B, A = M["r"], M["g"], M["b"], M["a"]
    r = noise.band_noise(n, ppm, R["lo_m"], R["hi_m"], R["seed"])
    g = noise.band_noise(n, ppm, G["lo_m"], G["hi_m"], G["seed"])
    b = aniso_noise(n, ppm, B["x_m"], B["y_m"], B["seed"])
    fine = noise.band_noise(n, ppm, A["fine_lo_m"], A["fine_hi_m"], A["seed"])
    w = A["fine_weight"]
    a = (r + w * fine) / math.sqrt(1.0 + w * w)
    out = np.stack([0.5 + R["scale"] * r, 0.5 + G["scale"] * g,
                    smoothstep(*B["edges"], b), smoothstep(*A["edges"], a)], axis=-1)
    return np.clip(out, 0.0, 1.0)


# --- грязь --------------------------------------------------------------------------------------

def grime(G: Params) -> tuple:
    """(RGBA цвета [px, px, 4], нормали [px, px, 3]): тёмно-охристая грязь, альфа — разрыв пятен."""
    n = G["px"]
    ppm = n / G["tile_m"]
    S = G["spectrum"]
    field = noise.band_noise(n, ppm, S["lo_m"], S["hi_m"], S["seed"], S["slope"])
    rgb = lab_color(G["L"] + G["L_std"] * field, G["chroma"], G["hue_deg"])
    A = G["alpha"]
    breakup = noise.band_noise(n, ppm, A["lo_m"], A["hi_m"], A["seed"])
    alpha = smoothstep(*A["edges"], breakup - A["dark_weight"] * field)  # темнее — плотнее
    nrm = normal_from_height(blur(field, G["normal_blur_px"]), G["normal_strength"], wrap=True)
    return np.concatenate([rgb, alpha[..., None]], axis=-1), nrm


# --- атлас декалей ------------------------------------------------------------------------------

def _res_path(rel: str) -> str:
    if not rel.startswith("game/"):
        raise ValueError("файл текстуры вне game/: %s" % rel)
    return "res://" + rel[len("game/"):]


def decal_rects(D: Params) -> list:
    """[(имя, [x, y, w, h], параметры декали)]: размер — round(size_m × px_per_m) от at_px.
    Падает, если прямоугольник вне атласа или пересекает другой."""
    ppm, size = D["px_per_m"], D["atlas_px"]
    out = []
    for name, it in D["items"].items():
        w, h = (int(round(s * ppm)) for s in it["size_m"])
        x, y = it["at_px"]
        if x < 0 or y < 0 or x + w > size or y + h > size:
            raise ValueError("декаль %s вне атласа: %s" % (name, [x, y, w, h]))
        for other, (ox, oy, ow, oh), _ in out:
            if not (x >= ox + ow or ox >= x + w or y >= oy + oh or oy >= y + h):
                raise ValueError("декали %s и %s пересекаются" % (name, other))
        out.append((name, [x, y, w, h], it))
    return out


def decal_layout(W: Params) -> dict:
    """Содержимое game/data/art/decals.json (описание атласа для одевальщика)."""
    D = W["decals"]
    return {"_doc": "Атлас декалей фасадов. Генерирует tools/blender/facade_kit/kit_lib/wear.py (run_locked.sh "
                    "textures2), руками не править. rect_px — [x, y, w, h] в px атласа цвета и нормалей, "
                    "строки сверху; ORM — тот же атлас в orm_px. Рамка pad_px внутри прямоугольника пустая.",
            "atlas_px": D["atlas_px"], "orm_px": D["orm_px"], "px_per_m": D["px_per_m"], "pad_px": D["pad_px"],
            "textures": {ch: _res_path("%s/%s" % (W["out_dir"], D[ch + "_file"])) for ch in ("albedo", "normal", "orm")},
            "decals": {name: {"kind": it["kind"], "rect_px": rect, "size_m": list(it["size_m"])}
                       for name, rect, it in decal_rects(D)}}


def _edge_window(h: int, w: int, px: float) -> np.ndarray:
    """1 внутри, плавно к 0 у краёв за px пикселей: форма не обрывается рамкой."""
    def ramp(n):
        i = np.arange(n)
        return smoothstep(0.0, px, np.minimum(i, n - 1 - i).astype(float))
    return ramp(h)[:, None] * ramp(w)[None, :]


def _mottled(C: Params, shape: tuple, ppm: float, band_m, seed: int) -> np.ndarray:
    """Цвет C (L*, насыщенность, оттенок) с пятнистой светлотой L_std."""
    return lab_color(C["L"] + C["L_std"] * noise_rect(*shape, ppm, band_m, seed), C["chroma"], C["hue_deg"])


def _decal_cell(h: int, w: int, it: Params, K: Params, D: Params) -> tuple:
    """(RGBA, нормали, ORM) одной декали [h, w] с пустой рамкой pad_px."""
    pad, ppm, seed = D["pad_px"], D["px_per_m"], it["seed"]
    inner = (h - 2 * pad, w - 2 * pad)
    shape, height, rim = decal_shapes.SHAPES[it["kind"]](*inner, K, ppm, seed)
    shape = np.clip(shape, 0.0, 1.0) * _edge_window(*inner, D["edge_px"])
    rgb = _mottled(K["color"], inner, ppm, K["mottle_m"], seed + 7)  # +7, +8 — свои потоки шума декали
    if rim is not None:  # у вида с кромкой поле rim_color обязательно
        rgb = rgb + (_mottled(K["rim_color"], inner, ppm, K["mottle_m"], seed + 8) - rgb) * rim[..., None]
    nrm = normal_from_height(height * _edge_window(*inner, D["edge_px"]), K["normal_strength"], wrap=False)
    orm = np.stack([1.0 - (1.0 - K["ao"]) * shape, np.full(inner, K["roughness"]), np.zeros(inner)], axis=-1)
    edge = ((pad, pad), (pad, pad), (0, 0))
    rgba = np.concatenate([np.pad(rgb, edge, mode="edge"), np.pad(shape * K["alpha_max"], pad)[..., None]], axis=-1)
    return rgba, np.pad(nrm, edge, mode="edge"), np.pad(orm, edge, mode="edge")


def decal_atlas(D: Params) -> tuple:
    """(цвет RGBA [atlas, atlas, 4], нормали [atlas, atlas, 3], ORM [orm, orm, 3]). Альфа прямая;
    RGB заполнен и под прозрачной частью декали, фон вне декалей — их средний цвет (нет каймы в мипах)."""
    size = D["atlas_px"]
    k = size // D["orm_px"]
    if k * D["orm_px"] != size:
        raise ValueError("wear.decals.orm_px должно делить atlas_px нацело")
    cells = [(rect, _decal_cell(rect[3], rect[2], it, D["kinds"][it["kind"]], D)) for _, rect, it in decal_rects(D)]
    albedo = np.zeros((size, size, 4))
    albedo[..., :3] = np.mean([c[0][..., :3].reshape(-1, 3).mean(0) for _, c in cells], axis=0)
    nrm = np.zeros((size, size, 3)) + (0.5, 0.5, 1.0)
    orm = np.zeros((size, size, 3)) + (1.0, 1.0, 0.0)
    for (x, y, w, h), cell in cells:
        for dst, src in zip((albedo, nrm, orm), cell):
            dst[y:y + h, x:x + w] = src
    orm = orm.reshape(size // k, k, size // k, k, 3).mean(axis=(1, 3))
    return albedo, nrm, orm


# --- запись файлов ------------------------------------------------------------------------------

def save_image(arr: np.ndarray, path: str, fmt: str, quality: int | None = None) -> None:
    """Картинка [h, w, 3|4] 0..1 (строки сверху) → PNG/JPEG через Blender, без преобразования цвета
    и без домножения на альфу (CHANNEL_PACKED: RGB под прозрачной альфой сохраняется)."""
    import bpy  # только в Blender; функции выше от него не зависят
    h, w, c = arr.shape
    img = bpy.data.images.new(os.path.basename(path), w, h, alpha=(c == 4))
    try:
        img.alpha_mode = "CHANNEL_PACKED"
        img.colorspace_settings.name = "Non-Color"
        rgba = np.ones((h, w, 4), np.float32)
        rgba[..., :c] = arr
        img.pixels.foreach_set(rgba[::-1].ravel())
        img.filepath_raw = path
        img.file_format = fmt
        if quality is None:
            img.save(filepath=path)
        else:
            img.save(filepath=path, quality=quality)
    finally:
        bpy.data.images.remove(img)


def _write_json(path: str, data: dict, indent=None) -> None:
    """Через временный файл: при падении посреди записи старый файл остаётся целым."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path + ".tmp", "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, ensure_ascii=False, indent=indent)
        f.write("\n")
    os.replace(path + ".tmp", path)


def _check_copy(arr: np.ndarray, root: str, check_dir: str, cls: str, name: str, ppm: float, source: str) -> None:
    """Копия цвета для tools/art/art_check.sh: <check_dir>/<класс>/<имя>.png + .json."""
    d = os.path.join(root, check_dir, cls)
    os.makedirs(d, exist_ok=True)
    save_image(arr, os.path.join(d, name + ".png"), "PNG")
    _write_json(os.path.join(d, name + ".json"), {"px_per_m": ppm, "source": source})


def build(W: Params, root: str) -> list:
    """Строит и пишет все карты износа, копии для проверки и decals.json. Возвращает пути от корня."""
    out, check = W["out_dir"], W["check_dir"]
    os.makedirs(os.path.join(root, out), exist_ok=True)
    written = []

    def put(arr, name, fmt, quality=None):
        rel = "%s/%s" % (out, name)
        save_image(arr, os.path.join(root, rel), fmt, quality)
        written.append(rel)
        return rel

    M = W["macro"]
    put(macro_map(M), M["file"], "PNG")

    G = W["grime"]
    rgba, nrm = grime(G)
    src = put(rgba, G["albedo_file"], "PNG")
    put(nrm, G["normal_file"], "JPEG", G["jpeg_quality"])
    _check_copy(rgba, root, check, "wear", os.path.splitext(G["albedo_file"])[0], G["px"] / G["tile_m"], src)

    D = W["decals"]
    albedo, nrm, orm = decal_atlas(D)
    src = put(albedo, D["albedo_file"], "PNG")
    put(nrm, D["normal_file"], "PNG")
    put(orm, D["orm_file"], "PNG")
    for name, (x, y, w, h), _ in decal_rects(D):  # по декали на картинку: цвет каждой — в цели класса
        _check_copy(albedo[y:y + h, x:x + w], root, check, "decal", "KF_Decals_" + name, D["px_per_m"], src)

    _write_json(os.path.join(root, D["json"]), decal_layout(W), indent=1)
    written.append(D["json"])
    return written
