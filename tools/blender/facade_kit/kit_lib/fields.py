"""Общие функции полей для слоя износа: smoothstep, Lab → sRGB, вытянутый шум, кадр шума,
размытие, нормали из высоты. Чистый numpy, без bpy. Массивы — строки сверху вниз."""
import math

import numpy as np

from kit_lib import noise

_M = np.array([[0.4124564, 0.3575761, 0.1804375],
               [0.2126729, 0.7151522, 0.0721750],
               [0.0193339, 0.1191920, 0.9503041]])  # sRGB → XYZ, как в tools/art/art_metrics.py
_WHITE = np.array([0.95047, 1.0, 1.08883])


def smoothstep(e0: float, e1: float, x: np.ndarray) -> np.ndarray:
    t = np.clip((x - e0) / (e1 - e0), 0.0, 1.0)
    return t * t * (3.0 - 2.0 * t)


def lab_to_srgb(L: np.ndarray, a: np.ndarray, b: np.ndarray) -> np.ndarray:
    """CIE Lab (D65) → sRGB 0..1, обратное к art_metrics.srgb_to_lab; вне охвата — обрезка."""
    fy = (np.asarray(L) + 16.0) / 116.0
    f = np.stack([fy + np.asarray(a) / 500.0, fy, fy - np.asarray(b) / 200.0], axis=-1)
    d = 6.0 / 29.0
    xyz = np.where(f > d, f ** 3, 3 * d * d * (f - 4.0 / 29.0)) * _WHITE
    lin = np.clip(xyz @ np.linalg.inv(_M).T, 0.0, 1.0)
    return np.where(lin <= 0.0031308, lin * 12.92, 1.055 * lin ** (1 / 2.4) - 0.055)


def lab_color(L: np.ndarray, chroma: float, hue_deg: float) -> np.ndarray:
    """Поле светлоты L* постоянного цвета (насыщенность, оттенок) → sRGB."""
    h = math.radians(hue_deg)
    return lab_to_srgb(L, np.full_like(L, chroma * math.cos(h)), np.full_like(L, chroma * math.sin(h)))


def aniso_noise(n: int, px_per_m: float, x_m, y_m, seed: int) -> np.ndarray:
    """Бесшовный шум, вытянутый по осям: длины волн по X в [x_m], по Y — в [y_m] метров. СКО 1."""
    rng = np.random.default_rng(seed)
    f = np.fft.fftfreq(n)
    wl = np.where(f != 0, 1.0 / np.maximum(np.abs(f), 1e-12), np.inf) / px_per_m
    in_x = (wl >= x_m[0]) & (wl <= x_m[1])
    in_y = (wl >= y_m[0]) & (wl <= y_m[1])
    amp = (in_y[:, None] & in_x[None, :]).astype(float)
    img = np.real(np.fft.ifft2(amp * np.exp(2j * np.pi * rng.random((n, n)))))
    return (img - img.mean()) / (img.std() + 1e-12)


def normal_from_height(h: np.ndarray, strength: float, wrap: bool) -> np.ndarray:
    """Карта нормалей (OpenGL, +Y вверх по картинке) из высоты; wrap — бесшовно по краям."""
    if wrap:
        dx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * 0.5
        dy = (np.roll(h, 1, 0) - np.roll(h, -1, 0)) * 0.5  # строка выше — «вверх»
    else:
        gy, dx = np.gradient(h)
        dy = -gy
    n = np.stack([-strength * dx, -strength * dy, np.ones_like(h)], axis=-1)
    n /= np.linalg.norm(n, axis=-1, keepdims=True)
    return n * 0.5 + 0.5


def blur(img: np.ndarray, sigma: float) -> np.ndarray:
    """Гауссово размытие через FFT, с заворотом краёв (у декалей формы до краёв не доходят)."""
    fy = np.fft.fftfreq(img.shape[0])[:, None]
    fx = np.fft.fftfreq(img.shape[1])[None, :]
    g = np.exp(-2.0 * (np.pi * sigma) ** 2 * (fx * fx + fy * fy))
    return np.real(np.fft.ifft2(np.fft.fft2(img) * g))


def noise_rect(h: int, w: int, ppm: float, band_m, seed: int) -> np.ndarray:
    """Шум полосы [band_m] метров на прямоугольнике h × w (кадр из квадрата). СКО ≈ 1."""
    return noise.band_noise(max(h, w), ppm, band_m[0], band_m[1], seed)[:h, :w]
