import numpy as np


def band_noise(n, px_per_m, lo_m, hi_m, seed, slope=-2.0):
    """Бесшовный (на торе) шум с энергией в полосе длин волн [lo_m; hi_m] метров. Нормирован: среднее 0, СКО 1."""
    rng = np.random.default_rng(seed)
    fy = np.fft.fftfreq(n)[:, None]
    fx = np.fft.fftfreq(n)[None, :]
    r = np.hypot(fy, fx)
    wl_m = np.where(r > 0, 1.0 / np.maximum(r, 1e-12), np.inf) / px_per_m
    amp = np.where((wl_m >= lo_m) & (wl_m <= hi_m), np.maximum(r, 1e-12) ** (slope / 2.0), 0.0)
    img = np.real(np.fft.ifft2(amp * np.exp(2j * np.pi * rng.random((n, n)))))
    return (img - img.mean()) / (img.std() + 1e-12)
