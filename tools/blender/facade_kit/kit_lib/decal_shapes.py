"""Процедурные формы декалей фасада (план): копоть, потёк, трещина, отбитая штукатурка,
сырость, мох. Никаких фото и чужих изображений.

Каждая форма — функция (h, w, K, ppm, seed) → (alpha, height, rim): массивы [h, w] внутренней части
прямоугольника декали (без рамки), строки сверху вниз, u — слева направо, v — сверху вниз (0..1).
alpha 0..1 — форма до alpha_max; height — рельеф для нормалей; rim — доля второго цвета (кромка
отбитой штукатурки) или None. Цвет, края и рамку накладывает wear.decal_atlas.
K — параметры вида из kit2_params.json → wear.decals.kinds. Шум со СКО 1 приводится к −1..1 как n / 2.
"""
import numpy as np

from kit_lib.fields import aniso_noise, blur, noise_rect, smoothstep


def _uv(h: int, w: int) -> tuple:
    return np.linspace(0.0, 1.0, h)[:, None], np.linspace(0.0, 1.0, w)[None, :]


def _unit(n: np.ndarray) -> np.ndarray:
    return np.clip(n / 2.0, -1.0, 1.0)


def soot(h, w, K, ppm, seed):
    """Копоть над окном или трубой: сильнее внизу (у источника), шире и слабее кверху, вертикальные струи."""
    v, u = _uv(h, w)
    lo, hi = K["width"]
    width = lo + (hi - lo) * (1.0 - v)
    streak = aniso_noise(max(h, w), ppm, K["streak_x_m"], K["streak_y_m"], seed)[:h, :w]
    depth = K["streak_depth"]
    plume = np.exp(-((u - 0.5) / width) ** 2) * v ** K["rise_gamma"] * (1.0 - depth + depth * _unit(streak))
    return np.clip(K["gain"] * plume, 0.0, 1.0), np.zeros((h, w)), None


def drip(h, w, K, ppm, seed):
    """Потёки ржавчины сверху вниз: первый — самый широкий и длинный, у центра; столбцы дрожат,
    сужаются книзу и бледнеют, на конце — капля."""
    rng = np.random.default_rng(seed)
    v, _ = _uv(h, w)
    x = np.arange(w)[None, :]
    alpha = np.zeros((h, w))
    for i in range(K["streaks"]):
        main = i == 0
        x0 = rng.uniform(*K["x_main"]) if main else rng.uniform(*K["x_other"])
        wid = (K["width_m"][1] if main else rng.uniform(*K["width_m"])) * ppm
        length = K["length"][1] if main else rng.uniform(*K["length"])
        wobble = K["wobble_m"] * ppm * noise_rect(h, 1, ppm, K["wobble_band_m"], seed + 10 + i)
        drop = np.exp(-((v - length) * h / (K["drop_len"] * wid)) ** 2)
        half = 0.5 * wid * (1.0 - K["taper"] * np.clip(v / length, 0, 1)) * (1.0 + K["drop_bulge"] * drop)
        body = smoothstep(half + 1.0, half - 1.0, np.abs(x - (x0 * w + wobble)))  # кромка ±1 px
        tip = v <= length + K["drop_len"] * wid / h
        alpha = np.maximum(alpha, body * tip * (1.0 - K["fade"] * v / length))
    return alpha, alpha.copy(), None


def _walk(rng, start, angle, steps, K, pts, branches_left):
    """Случайное блуждание трещины; изредка (в среднем раз за ход) отводит ветку вдвое короче."""
    p = np.array(start, float)
    lo, hi = K["branch_turn_rad"]
    for s in range(steps):
        angle += rng.normal(0.0, K["turn_rad"])
        p = p + K["step_px"] * np.array([np.cos(angle), np.sin(angle)])
        pts.append(p.copy())
        if branches_left[0] > 0 and s > steps // 4 and rng.random() < 2.0 / steps:
            branches_left[0] -= 1
            _walk(rng, p, angle + rng.choice((-1.0, 1.0)) * rng.uniform(lo, hi), steps // 2, K, pts, branches_left)


def crack(h, w, K, ppm, seed):
    """Трещина: ломаная с ветками из точки около центра в обе стороны, тонкая тёмная линия с мягким
    ореолом, рельеф — бороздка."""
    rng = np.random.default_rng(seed)
    steps = int(K["length_m"] * ppm / K["step_px"] / 2)
    if steps < 1:
        raise ValueError("wear.decals.kinds.crack: length_m меньше двух шагов step_px")
    lo, hi = K["start_range"]
    start = (w * rng.uniform(lo, hi), h * rng.uniform(lo, hi))
    a0 = rng.uniform(0, 2 * np.pi)
    pts, left = [], [K["branches"]]
    _walk(rng, start, a0, steps, K, pts, left)
    _walk(rng, start, a0 + np.pi, steps, K, pts, left)
    acc = np.zeros((h, w))
    xy = np.rint(np.array(pts)).astype(int)
    ok = (xy[:, 0] >= 0) & (xy[:, 0] < w) & (xy[:, 1] >= 0) & (xy[:, 1] < h)
    np.add.at(acc, (xy[ok, 1], xy[ok, 0]), 1.0)

    def line(sigma):  # прямая с плотностью 1/step после размытия даёт ≈ 1 на оси
        return np.clip(blur(acc, sigma) * K["step_px"] * np.sqrt(2 * np.pi) * sigma, 0.0, 1.0)

    core = np.clip(line(K["width_px"] / 2.0) * K["core_gain"], 0.0, 1.0)
    return np.maximum(core, line(K["halo_px"]) * K["halo_alpha"]), -core, None


def spall(h, w, K, ppm, seed):
    """Отбитая штукатурка: рваное пятно, внутри — нижний слой (цвет color), по кромке шириной rim_px —
    светлый скол (rim_color); углубление набирается за depth_px от кромки."""
    rng = np.random.default_rng(seed)
    v, u = _uv(h, w)
    cx, cy = rng.uniform(*K["center_range"], 2)
    r = np.hypot((u - cx) * 2.0, (v - cy) * 2.0)  # 1 — край прямоугольника
    bound = K["radius"] * (1.0 + K["jag"] * _unit(noise_rect(h, w, ppm, K["jag_m"], seed)))
    s = (bound - r) * 0.5 * min(h, w)  # примерно px до кромки, > 0 внутри
    alpha = smoothstep(-1.0, 1.0, s)
    rim = smoothstep(K["rim_px"] + 1.0, K["rim_px"] - 1.0, s) * alpha
    return alpha, -smoothstep(0.0, K["depth_px"], s), rim


def damp(h, w, K, ppm, seed):
    """Сырость у цоколя: полоса снизу высотой edge_height ± edge_amp с неровной кромкой."""
    v, _ = _uv(h, w)
    edge = K["edge_height"] + K["edge_amp"] * _unit(noise_rect(1, w, ppm, K["edge_m"], seed))
    alpha = smoothstep(-K["soft_px"], K["soft_px"], (edge - (1.0 - v)) * h)
    return alpha, np.zeros((h, w)), None


def moss(h, w, K, ppm, seed):
    """Мох у цоколя: пятна, гуще книзу (ниже bias_from по высоте декали), бугристый рельеф."""
    v, _ = _uv(h, w)
    patch = noise_rect(h, w, ppm, K["patch_m"], seed)
    alpha = smoothstep(*K["edges"], patch / 2 + K["bias"] * (v - K["bias_from"]))
    bumps = 0.5 + 0.5 * _unit(noise_rect(h, w, ppm, K["bump_m"], seed + 1))
    return alpha, alpha * bumps, None


SHAPES = {"soot": soot, "drip": drip, "crack": crack, "spall": spall, "damp": damp, "moss": moss}
