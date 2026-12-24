"""Тесты слоя износа: карта крупной вариации, грязь, атлас декалей. Параметры — настоящие,
из kit2_params.json → wear; цели — из tools/art/art_targets.json."""
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
sys.path.insert(0, os.path.join(ROOT, "tools", "art"))

import art_check as ac  # noqa: E402
import art_metrics as am  # noqa: E402
from kit_lib import fields, noise, wear  # noqa: E402

P = wear.load_wear_params()
TARGETS = json.load(open(os.path.join(ROOT, "tools", "art", "art_targets.json"), encoding="utf-8"))
_cache = {}


def _macro():
    if "macro" not in _cache:
        _cache["macro"] = wear.macro_map(P["macro"])
    return _cache["macro"]


def _atlas():
    if "atlas" not in _cache:
        _cache["atlas"] = wear.decal_atlas(P["decals"])
    return _cache["atlas"]


def _seam_ok(ch):
    """Шов «правый край ↔ левый» и «верх ↔ низ» не резче соседних столбцов и строк внутри × 1,5."""
    inner_x = np.abs(np.diff(ch, axis=1)).mean()
    inner_y = np.abs(np.diff(ch, axis=0)).mean()
    seam_x = np.abs(ch[:, -1] - ch[:, 0]).mean()
    seam_y = np.abs(ch[-1, :] - ch[0, :]).mean()
    return seam_x <= 1.5 * inner_x and seam_y <= 1.5 * inner_y


def _band_share(ch, lo_px, hi_px):
    """Доля энергии (без постоянной) на длинах волн [lo_px; hi_px]."""
    n = ch.shape[0]
    p = np.abs(np.fft.fft2(ch - ch.mean())) ** 2
    r = np.hypot(np.fft.fftfreq(n)[:, None], np.fft.fftfreq(n)[None, :])
    wl = np.where(r > 0, 1.0 / np.maximum(r, 1e-12), np.inf)
    return float(p[(wl >= lo_px) & (wl <= hi_px)].sum() / p.sum())


def test_macro_shape_and_range():
    m = _macro()
    n = P["macro"]["px"]
    assert m.shape == (n, n, 4), m.shape
    assert m.min() >= 0.0 and m.max() <= 1.0


def test_macro_r_and_g_are_seamless():
    m = _macro()
    assert _seam_ok(m[..., 0]) and _seam_ok(m[..., 1])


def test_macro_r_energy_in_quarter_to_one_metre():
    """R — пятна 0,25–1 м: при 512 px на 6 м это длины волн ≈ 21–85 px."""
    M = P["macro"]
    ppm = M["px"] / M["tile_m"]
    share = _band_share(_macro()[..., 0], M["r"]["lo_m"] * ppm, M["r"]["hi_m"] * ppm)
    assert share > 0.9, share


def test_macro_streaks_are_vertical():
    """B — потёки: перепад поперёк (по X) заметно больше, чем вдоль (по Y)."""
    b = _macro()[..., 2]
    across = np.abs(np.diff(b, axis=1)).mean()
    along = np.abs(np.diff(b, axis=0)).mean()
    assert across > 2.0 * along, (across, along)


def _upsample_wrap(img, k):
    """Билинейное увеличение в k раз с заворотом краёв (так GPU фильтрует повторяющуюся текстуру)."""
    for axis in (0, 1):
        n = img.shape[axis]
        x = (np.arange(n * k) + 0.5) / k - 0.5
        i0 = np.floor(x).astype(int)
        t = (x - i0).reshape([-1 if a == axis else 1 for a in range(img.ndim)])
        img = np.take(img, i0 % n, axis=axis) * (1 - t) + np.take(img, (i0 + 1) % n, axis=axis) * t
    return img


def _shade_like_facade(base_srgb, macro, light, patch):
    """Формула шейдера фасада (план) без износа и потёков: альбедо в линейном цвете
    × (1 + light·(2R − 1) + patch·(2G − 1)). Карта растягивается до плотности основы с заворотом."""
    k = base_srgb.shape[0] // macro.shape[0]
    up = _upsample_wrap(macro[..., :2], k)
    lin = np.where(base_srgb <= 0.04045, base_srgb / 12.92, ((base_srgb + 0.055) / 1.055) ** 2.4)
    lin = lin * (1.0 + light * (2 * up[..., :1] - 1) + patch * (2 * up[..., 1:2] - 1))
    lin = np.clip(lin, 0.0, 1.0)
    return np.where(lin <= 0.0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - 0.055)


def test_macro_on_neutral_base_stays_in_composite_corridor():
    """Крупная вариация на нейтральной серой основе (степенной закон, наклон — середина коридора,
    без выделенного масштаба):
    доля крупного мазка составной картинки — в коридоре, мелкий шум не растёт, а сама
    вариация добавляет энергию именно в полосу крупного мазка."""
    M, C = P["macro"], P["macro"]["composite_check"]
    ppm = TARGETS["density"]["target_px_per_m"]
    n = int(round(M["tile_m"] * ppm))  # один повтор карты: картинка остаётся бесшовной
    S = C["base_spectrum"]
    field = noise.band_noise(n, ppm, S["lo_m"], S["hi_m"], S["seed"], S["slope"])
    L = C["base_L"] + C["base_L_std"] * field
    base = fields.lab_to_srgb(L, np.zeros_like(L), np.zeros_like(L))
    shaded = _shade_like_facade(base, _macro(), C["macro_light"], C["macro_patch"])
    spec = TARGETS["spectrum"]
    base_stats = am.spectrum_stats(am.srgb_to_lab(base)[0])
    before = base_stats["bands"]
    after = am.spectrum_stats(am.srgb_to_lab(shaded)[0])["bands"]
    lo, hi = TARGETS["composite"]["big"]
    big = after[spec["big_band"]]
    print("     основа: наклон %.3f, крупный %.3f, мелкий %.4f; с вариацией: крупный %.3f, мелкий %.4f"
          % (base_stats["slope"], before[spec["big_band"]], before[spec["fine_band"]], big, after[spec["fine_band"]]))
    assert lo <= before[spec["big_band"]] <= hi and before[spec["fine_band"]] <= TARGETS["composite"]["fine_max"], \
        "основа сама вне коридора — тест ничего не проверяет"
    assert lo <= big <= hi, big
    assert after[spec["fine_band"]] <= TARGETS["composite"]["fine_max"]
    assert big > before[spec["big_band"]]


def test_grime_is_seamless():
    rgba, nrm = wear.grime(P["grime"])
    n = P["grime"]["px"]
    assert rgba.shape == (n, n, 4) and nrm.shape == (n, n, 3)
    for ch in (rgba[..., 0], rgba[..., 3], nrm[..., 0]):
        assert _seam_ok(ch)


def test_lab_round_trip():
    rng = np.random.default_rng(3)
    rgb = rng.uniform(0.05, 0.95, (16, 16, 3))
    assert np.abs(fields.lab_to_srgb(*am.srgb_to_lab(rgb)) - rgb).max() < 1e-4


def test_decals_json_matches_layout_and_density():
    """decals.json свежий (совпадает с раскладкой из параметров), прямоугольники внутри атласа
    и не пересекаются, size_m × px_per_m ≈ rect_px (±2 px), плотность — в цели декалей."""
    D = P["decals"]
    with open(os.path.join(ROOT, D["json"]), encoding="utf-8") as f:
        doc = json.load(f)
    assert doc == wear.decal_layout(P), "decals.json устарел: run_locked.sh textures2"
    ppm, size = doc["px_per_m"], doc["atlas_px"]
    lo, hi = TARGETS["density"]["decal"]
    assert lo <= ppm <= hi
    rects = []
    for name, d in doc["decals"].items():
        x, y, w, h = d["rect_px"]
        assert 0 <= x and 0 <= y and x + w <= size and y + h <= size, name
        assert abs(d["size_m"][0] * ppm - w) <= 2 and abs(d["size_m"][1] * ppm - h) <= 2, name
        for other, (ox, oy, ow, oh) in rects:
            assert x >= ox + ow or ox >= x + w or y >= oy + oh or oy >= y + h, (name, other)
        rects.append((name, (x, y, w, h)))


def test_decal_alpha_is_empty_outside_shapes():
    """Альфа = 0 в рамке каждой декали (от протекания мипов) и вне всех прямоугольников;
    у каждой декали есть непрозрачная часть — её цвет проверяет art_check."""
    albedo, _, _ = _atlas()
    D = P["decals"]
    pad = D["pad_px"]
    alpha = albedo[..., 3].copy()
    for name, d in wear.decal_layout(P)["decals"].items():
        x, y, w, h = d["rect_px"]
        cell = alpha[y:y + h, x:x + w]
        frame = np.ones_like(cell, bool)
        frame[pad:h - pad, pad:w - pad] = False
        assert cell[frame].max() == 0.0, name
        assert (cell > 0.5).sum() > 0.005 * w * h, name
        alpha[y:y + h, x:x + w] = 0.0
    assert alpha.max() == 0.0


def test_decal_maps_sizes():
    albedo, nrm, orm = _atlas()
    D = P["decals"]
    assert albedo.shape == (D["atlas_px"], D["atlas_px"], 4)
    assert nrm.shape == (D["atlas_px"], D["atlas_px"], 3)
    assert orm.shape == (D["orm_px"], D["orm_px"], 3)


def test_normal_map_is_opengl_y_up():
    """Высота растёт вверх по картинке (к строке 0) и вправо: нормаль наклонена вниз и влево —
    G < 0,5 и R < 0,5 (OpenGL, как ждёт Godot). Обе ветки: с заворотом и без."""
    n = 32
    rows, cols = np.mgrid[0:n, 0:n].astype(float)
    h = (n - 1 - rows) * 0.1 + cols * 0.1
    for wrap in (False, True):
        nrm = fields.normal_from_height(h, 1.0, wrap)[8:-8, 8:-8]  # без шва заворота
        assert (nrm[..., 1] < 0.5).all() and (nrm[..., 0] < 0.5).all(), wrap


def test_decal_rgb_is_filled_under_transparent_frame():
    """Под пустой рамкой декали — её же цвет (продолжение крайних пикселей), а не фон: нет каймы в мипах."""
    albedo, _, _ = _atlas()
    pad = P["decals"]["pad_px"]
    for name, (x, y, w, h), _ in wear.decal_rects(P["decals"]):
        cell = albedo[y:y + h, x:x + w, :3]
        assert np.allclose(cell[0, pad:w - pad], cell[pad, pad:w - pad]), name
        assert np.allclose(cell[pad:h - pad, 0], cell[pad:h - pad, pad]), name


def test_decal_orm_ranges():
    """ORM 0..1, металла нет, у трещины затенение в бороздке меньше 1."""
    _, _, orm = _atlas()
    D = P["decals"]
    assert orm.min() >= 0.0 and orm.max() <= 1.0 and orm[..., 2].max() == 0.0
    k = D["atlas_px"] // D["orm_px"]
    x, y, w, h = wear.decal_layout(P)["decals"]["crack"]["rect_px"]
    assert orm[y // k:(y + h) // k, x // k:(x + w) // k, 0].min() < 1.0 - 0.5 * (1.0 - D["kinds"]["crack"]["ao"])


def test_save_image_keeps_row_order_and_straight_alpha():
    """Запись через Blender и чтение art_check: строки сверху вниз, RGB под альфой 0 сохраняется."""
    import tempfile
    h, w = 6, 8
    rgba = np.zeros((h, w, 4))
    rgba[..., 0] = np.arange(h)[:, None] / (h - 1)
    rgba[..., 1] = np.arange(w)[None, :] / (w - 1)
    rgba[..., 2] = 0.3
    rgba[..., 3] = (np.arange(w)[None, :] >= w // 2).astype(float)
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "probe.png")
        wear.save_image(rgba, path, "PNG")
        back = ac.load_rgba(path)
    assert np.abs(back - rgba).max() <= 1.0 / 255.0 + 1e-6


def test_missing_field_names_its_path():
    try:
        wear.Params({"decals": {}}, "wear")["decals"]["atlas_px"]
    except KeyError as e:
        assert "wear.decals.atlas_px" in str(e), e
    else:
        raise AssertionError("нет ошибки на отсутствующее поле")
