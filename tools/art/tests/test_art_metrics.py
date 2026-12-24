"""Синтетические проверки метрик (art_metrics) и сравнения с целями (art_check). Без bpy.

Запуск: "$BLENDER" --background --factory-startup --python-exit-code 1 --python tools/art/tests/test_art_metrics.py
"""
import json, os, sys
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
import art_metrics as am
import art_check as ac

TARGETS = {
    "spectrum": {"slope": [-2.5, -2.0], "big_band": "128-512", "fine_band": "2-8"},
    "classes": {
        "plaster": {"L": [35, 55], "chroma": [3, 10], "hue": [75, 95], "contrast": [10, 35],
                    "big": [0.55, 0.75], "fine_max": 0.02},
        "glass": {"L": [15, 45], "chroma": [0, 8]},
    },
    "composite": {"big": [0.55, 0.70], "fine_max": 0.02},
}
GOOD_PLASTER = {"L": 45.0, "chroma": 6.0, "hue": 85.0, "contrast": 20.0, "slope": -2.2,
                "bands": {"2-8": 0.01, "8-32": 0.1, "32-128": 0.2, "128-512": 0.65}}


def power_law_noise(n, slope, seed):
    rng = np.random.default_rng(seed)
    fy = np.fft.fftfreq(n)[:, None]
    fx = np.fft.fftfreq(n)[None, :]
    r = np.hypot(fy, fx)
    amp = np.where(r > 0, np.maximum(r, 1e-12) ** (slope / 2.0), 0.0)
    spec = amp * np.exp(2j * np.pi * rng.random((n, n)))
    img = np.real(np.fft.ifft2(spec))
    return (img - img.mean()) / img.std()


def test_slope_of_power_law_noise():
    L = 50 + 8 * power_law_noise(1024, -2.2, 1)
    assert abs(am.spectrum_stats(L)["slope"] - (-2.2)) < 0.08


def test_sine_falls_into_its_band():
    n = 1024
    x = np.arange(n)[None, :].repeat(n, 0)
    L = 50 + 10 * np.sin(2 * np.pi * x / 256.0)  # длина волны 256 px
    assert am.spectrum_stats(L)["bands"]["128-512"] > 0.99


def test_fine_sine_falls_into_fine_band():
    n = 512
    x = np.arange(n)[None, :].repeat(n, 0)
    L = 50 + 10 * np.sin(2 * np.pi * x / 4.0)  # длина волны 4 px
    assert am.spectrum_stats(L)["bands"]["2-8"] > 0.99


def test_power_law_tile_meets_style_targets():
    # Цели согласованы с методом: шум с наклоном внутри коридора на тайле 4 м (2048 px) даёт
    # крупный мазок и мелкий шум в коридоре. В крупной полосе всего три кольца, разброс между
    # реализациями шума большой (±0,1), поэтому берётся медиана по 16 реализациям. Медиана при −2,0…−2,5:
    # крупный 0,56…0,74, мелкий 0,022…0,004 — края коридора почти на границах целей (на −2,0 мелкий шум
    # чуть выше 0,02), поэтому проверяются наклоны внутри коридора.
    for slope in (-2.1, -2.3):
        runs = [am.spectrum_stats(50 + 8 * power_law_noise(2048, slope, seed))["bands"] for seed in range(16)]
        big = float(np.median([b["128-512"] for b in runs]))
        fine = float(np.median([b["2-8"] for b in runs]))
        assert 0.55 <= big <= 0.75 and fine <= 0.02, (slope, big, fine)


# Калибровка: набор F (game/assets/kit_original, без Trim) при 1024 тексель/м. Контрольные числа
# эталонного метода спектра: наклон, крупный мазок, мелкий шум. Медианы — по этим 10 текстурам.
CALIBRATION = {"Brick_Dark": (-2.459, 0.047, 0.016), "Brick_Red": (-1.530, 0.116, 0.156),
               "Brick_Yellow": (-1.547, 0.118, 0.153), "Grate": (-1.649, 0.058, 0.147),
               "Harl": (-2.084, 0.789, 0.005), "Stucco": (-2.078, 0.789, 0.005),
               "Slate": (-1.559, 0.299, 0.130), "Ashlar": (-1.960, 0.389, 0.078),
               "Rubble": (-2.298, 0.585, 0.014), "Wood": (-1.808, 0.176, 0.096)}
CALIBRATION_MEDIANS = (-1.884, 0.237, 0.087)
CALIBRATION_PX_PER_M = 1024
SLOPE_TOL, SHARE_TOL = 0.05, 0.02


def _calibration_stats():
    kit = os.path.join(ac.ROOT, "game", "assets", "kit_original")
    out = {}
    for name in CALIBRATION:
        rgb = ac.load_rgba(os.path.join(kit, "kit_original_KO_%s_diff.jpg" % name))[..., :3]
        L = am.srgb_to_lab(am.resample_to_density(rgb, CALIBRATION_PX_PER_M, 512))[0]
        st = am.spectrum_stats(L)
        out[name] = (st["slope"], st["bands"][TARGETS["spectrum"]["big_band"]],
                     st["bands"][TARGETS["spectrum"]["fine_band"]])
    return out


def _assert_close(got, want, what):
    tol = (SLOPE_TOL, SHARE_TOL, SHARE_TOL)
    bad = [i for i in range(3) if abs(got[i] - want[i]) > tol[i]]
    assert not bad, "%s: наше %s, контроль %s" % (what, tuple(round(g, 3) for g in got), want)


def test_spectrum_matches_calibration_set():
    stats = _calibration_stats()
    for name, want in CALIBRATION.items():
        _assert_close(stats[name], want, name)
    medians = tuple(float(np.median([s[i] for s in stats.values()])) for i in range(3))
    _assert_close(medians, CALIBRATION_MEDIANS, "медианы")


def test_lab_of_mid_grey():
    rgb = np.full((8, 8, 3), 0.5, np.float32)  # sRGB 0.5 → L* ≈ 53.4, без цвета
    st = am.color_stats(rgb)
    assert abs(st["L"] - 53.39) < 0.1 and st["chroma"] < 0.01


def test_lab_of_srgb_red():
    st = am.color_stats(np.full((4, 4, 3), (1.0, 0.0, 0.0), np.float32))
    # sRGB (255, 0, 0) → Lab (53.24, 80.09, 67.20): насыщенность 104.55, оттенок 40.0°
    assert abs(st["L"] - 53.24) < 0.1 and abs(st["chroma"] - 104.55) < 0.2 and abs(st["hue"] - 40.0) < 0.2


def test_color_stats_ignores_transparent_pixels():
    rgb = np.zeros((4, 4, 3), np.float32)
    rgb[:2] = 0.5
    alpha = np.zeros((4, 4), np.float32)
    alpha[:2] = 1.0
    assert abs(am.color_stats(rgb, alpha)["L"] - 53.39) < 0.1


def test_resample_halves_size():
    rgb = np.zeros((2048, 2048, 3), np.float32)
    assert am.resample_to_density(rgb, 1024, 512).shape == (1024, 1024, 3)


def test_resample_is_bilinear_with_aligned_corners():
    # узлы x = i · (n − 1) / (m − 1): крайние отсчёты и линейный градиент сохраняются точно
    ramp = np.linspace(0.0, 1.0, 1024)[None, :, None].repeat(4, 0).repeat(3, 2)
    out = am.resample_to_density(ramp, 1024, 512)
    assert out.shape == (2, 512, 3) and np.allclose(out[0, :, 0], np.linspace(0.0, 1.0, 512), atol=1e-6)


def test_resample_up_doubles_size():
    rgb = np.full((256, 128, 3), 0.25, np.float32)
    out = am.resample_to_density(rgb, 256, 512)
    assert out.shape == (512, 256, 3) and np.allclose(out, 0.25, atol=1e-5)


def test_resample_rounds_fractional_size():
    assert am.resample_to_density(np.zeros((301, 300, 3), np.float32), 768, 512).shape == (201, 200, 3)


def test_evaluate_good_plaster_is_ok():
    rows = ac.evaluate(GOOD_PLASTER, TARGETS, "plaster")
    assert set(rows) == {"L", "chroma", "hue", "contrast", "slope", "big", "fine"}
    assert all(r["ok"] for r in rows.values())


def test_evaluate_flags_fine_noise():
    stats = dict(GOOD_PLASTER, bands=dict(GOOD_PLASTER["bands"], **{"2-8": 0.05}))
    rows = ac.evaluate(stats, TARGETS, "plaster")
    assert not rows["fine"]["ok"] and rows["fine"]["range"] == [0.0, 0.02]
    assert rows["big"]["ok"]


def test_evaluate_glass_has_only_colour():
    assert set(ac.evaluate(GOOD_PLASTER, TARGETS, "glass")) == {"L", "chroma"}


def test_evaluate_composite_uses_composite_spectrum():
    rows = ac.evaluate(GOOD_PLASTER, TARGETS, "composite_plaster")
    assert set(rows) == {"big", "fine"} and rows["big"]["range"] == [0.55, 0.70]


def test_repo_targets_are_valid():
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "art_targets.json")
    with open(path, encoding="utf-8") as f:
        ac.validate_targets(json.load(f), "art_targets.json")


def test_targets_missing_field_names_its_path():
    broken = json.loads(json.dumps(TARGETS))
    broken["density"] = {"target_px_per_m": 512}
    try:
        ac.validate_targets(broken, "t.json")
    except ac.CheckError as e:
        assert "t.json → density" in str(e) and "architecture" in str(e), str(e)
        return
    raise AssertionError("ожидалась ошибка с путём до поля")


def test_evaluate_unknown_class_fails():
    try:
        ac.evaluate(GOOD_PLASTER, TARGETS, "marble")
    except KeyError as e:
        assert "marble" in str(e)
        return
    raise AssertionError("ожидалась ошибка неизвестного класса")


if __name__ == "__main__":
    fails = 0
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            try:
                fn(); print("ok  ", name)
            except Exception as e:  # падение и ошибка теста считаются одинаково
                fails += 1; print("FAIL", name, type(e).__name__, e)
    print("итог: %d упало" % fails)
    sys.exit(1 if fails else 0)
