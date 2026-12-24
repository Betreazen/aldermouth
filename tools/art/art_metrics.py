"""Метрики цвета и фактуры наших текстур. Цели —

Чистые функции на numpy, без bpy: их гоняют тесты и art_check.py.

Метод спектра (в нём сняты коридоры наклона и долей в art_targets.json):
1. Текстура пересэмплирована к 512 тексель/м билинейно (resample_to_density), канал — L* из Lab.
2. Окно — квадрат WINDOW_PX × WINDOW_PX из верхнего левого угла (у текстуры меньше — квадрат её
   размера). Одно окно, без усреднения: у тайла 4 м (2048 px) это его верхний левый метр.
3. Вычесть среднее, умножить на окно Ханна по обеим осям, 2D БПФ, мощность — квадрат модуля.
4. Кольцо r — целая часть радиуса частоты в циклах на окно; длина волны кольца — 512 / r текселей.
   Берётся средняя мощность кольца, а не сумма.
5. Наклон — прямая МНК в осях log(средняя мощность) от log(r) по кольцам RING_MIN..RING_MAX.
6. Доля полосы — сумма средних мощностей её колец, делённая на ту же сумму по RING_MIN..RING_MAX.

Ориентир на наборе калибровки (тест test_spectrum_matches_calibration_set): медианы наклона ≈ −1,9,
крупного мазка ≈ 0,24, мелкого шума ≈ 0,09.
"""
import numpy as np

WINDOW_PX = 512  # сторона окна спектра, тексели при 512 тексель/м — 1 м
# Кольца в циклах на WINDOW_PX. 0 — среднее, 1 — период самого окна; 256 и дальше — Найквист и углы.
RING_MIN, RING_MAX = 2, 255
# Полосы — включительные диапазоны колец, без пересечений, покрывают RING_MIN..RING_MAX. Имя — длины
# волн в текселях (ключи big_band/fine_band в art_targets.json); окно 512 срезает их до фактических:
BANDS_RING = {"128-512": (2, 4),     # крупный мазок: 256, 171, 128 тексел. (0,25–0,5 м)
              "32-128": (5, 16),     # 102–32 текселя
              "8-32": (17, 64),      # 30–8 текселей (кладка кирпича)
              "2-8": (65, 255)}      # мелкий шум: длина волны строго меньше 8 текселей (4–16 мм)
_M = np.array([[0.4124564, 0.3575761, 0.1804375],
               [0.2126729, 0.7151522, 0.0721750],
               [0.0193339, 0.1191920, 0.9503041]])
_WHITE = np.array([0.95047, 1.0, 1.08883])  # D65


def srgb_to_lab(rgb: np.ndarray) -> tuple:
    """sRGB 0..1 [..., 3] → (L*, a*, b*), белая точка D65."""
    rgb = np.asarray(rgb, np.float64)
    lin = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
    xyz = lin @ _M.T / _WHITE
    d = 6.0 / 29.0
    f = np.where(xyz > d ** 3, np.cbrt(xyz), xyz / (3 * d * d) + 4.0 / 29.0)
    return 116 * f[..., 1] - 16, 500 * (f[..., 0] - f[..., 1]), 200 * (f[..., 1] - f[..., 2])


def color_stats(rgb: np.ndarray, alpha: np.ndarray | None = None) -> dict:
    """Светлота, её СКО, насыщенность (средняя длина (a, b)), оттенок (угол среднего (a, b), °),
    контраст (95-й минус 5-й перцентиль L*). С alpha — только пиксели с alpha > 0,5."""
    L, a, b = srgb_to_lab(rgb)
    if alpha is not None:
        keep = alpha > 0.5
        if not keep.any():
            raise ValueError("нет непрозрачных пикселей (alpha > 0,5)")
        L, a, b = L[keep], a[keep], b[keep]
    return {"L": float(L.mean()), "L_std": float(L.std()), "chroma": float(np.hypot(a, b).mean()),
            "hue": float(np.degrees(np.arctan2(b.mean(), a.mean())) % 360.0),
            "contrast": float(np.percentile(L, 95) - np.percentile(L, 5))}


def spectrum_stats(L: np.ndarray) -> dict:
    """Наклон и доли полос радиального спектра мощности L* (метод — в шапке модуля)."""
    n = min(WINDOW_PX, *L.shape)
    x = np.asarray(L[:n, :n], np.float64)
    hann = np.hanning(n)
    P = np.abs(np.fft.fft2((x - x.mean()) * np.outer(hann, hann))) ** 2
    f = np.fft.fftfreq(n) * n
    ring = np.hypot(f[:, None], f[None, :]).astype(int).ravel()  # целая часть радиуса
    mean = np.bincount(ring, P.ravel()) / np.maximum(np.bincount(ring), 1)
    r = np.arange(mean.size) * WINDOW_PX / n  # кольцо в циклах на WINDOW_PX (окно меньше 512 — дробное)
    use = (r >= RING_MIN) & (r < RING_MAX + 1)
    total = mean[use].sum()
    if total <= 0:
        raise ValueError("нет энергии в кольцах %d–%d: плоская картинка" % (RING_MIN, RING_MAX))
    bands = {name: float(mean[(r >= lo) & (r < hi + 1)].sum() / total) for name, (lo, hi) in BANDS_RING.items()}
    slope = float(np.polyfit(np.log(r[use]), np.log(mean[use] + 1e-12), 1)[0])
    return {"slope": slope, "bands": bands}


def _linear_axis(a: np.ndarray, m: int, axis: int) -> np.ndarray:
    """Линейная интерполяция одной оси до m отсчётов; крайние отсчёты совпадают с исходными."""
    n = a.shape[axis]
    if m == n:
        return a
    x = np.linspace(0.0, n - 1, m)
    i0 = np.minimum(x.astype(int), n - 2)
    w = (x - i0).reshape((-1,) + (1,) * (a.ndim - axis - 1))
    return np.take(a, i0, axis) * (1 - w) + np.take(a, i0 + 1, axis) * w


def resample_to_density(rgb: np.ndarray, px_per_m_src: float, px_per_m_dst: float = 512) -> np.ndarray:
    """Привести картинку [h, w, c] к плотности px_per_m_dst билинейно, без предфильтра: новый
    размер — round(h · dst / src), узлы — x = i · (h − 1) / (m − 1), как scipy.ndimage.zoom(order=1)."""
    if px_per_m_src == px_per_m_dst:
        return rgb
    h, w = rgb.shape[:2]
    out = np.asarray(rgb, np.float64)
    for axis, size in ((0, h), (1, w)):
        out = _linear_axis(out, max(2, round(size * px_per_m_dst / px_per_m_src)), axis)
    return out.astype(np.float32)
