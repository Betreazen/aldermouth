"""Проверка наших текстур по целям стиля (tools/art/art_targets.json). Запуск — через Python из Blender:

  tools/art/art_check.sh <папка> [--targets <json>] [--manifest <kit_manifest.json>] [--report <путь без расширения>]

Класс текстуры — имя подпапки (`brick/`, `plaster/`, …, `composite_brick/`). Рядом с каждой картинкой
`<имя>.png|jpg` лежит `<имя>.json`: {"px_per_m": <плотность>, "source": "<исходник от корня репозитория>"}.
`source` обязателен только с --report: в TSV пишется sha256 исходника, а не копии для проверки.
Составные снимки (`composite_*`) только в отчёт: код выхода от них не зависит (план).
Код выхода: 0 — всё в цели, 1 — есть строки вне цели, 2 — ошибка входных данных.
"""
import argparse
import hashlib
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import art_metrics as am  # noqa: E402

ROOT = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
IMAGE_EXT = (".png", ".jpg", ".jpeg")
COMPOSITE = "composite_"
COLOR_KEYS = ("L", "chroma", "hue", "contrast")


class CheckError(Exception):
    """Ошибка входных данных: нет файла, поля, класса."""


def validate_targets(t: dict, where: str) -> None:
    """Все поля целей, которые читает проверка, есть; иначе CheckError с путём до поля."""
    for key, sub in (("density", ("target_px_per_m", "architecture", "roof", "decal", "kinds", "default_kind")),
                     ("spectrum", ("slope", "big_band", "fine_band")), ("composite", ("big", "fine_max"))):
        block = _field(t, key, where)
        for k in sub:
            _field(block, k, "%s → %s" % (where, key))
    for name, c in _field(t, "classes", where).items():
        for k in ("L", "chroma"):
            _field(c, k, "%s → classes.%s" % (where, name))
        if ("big" in c) != ("fine_max" in c):
            raise CheckError("в %s → classes.%s поля big и fine_max задаются вместе" % (where, name))


def _row(value: float, lo: float, hi: float) -> dict:
    return {"value": value, "range": [lo, hi], "ok": bool(lo <= value <= hi)}


def evaluate(stats: dict, targets: dict, cls: str) -> dict:
    """Метрики одной текстуры против целей класса: {метрика: {value, range, ok}}.
    Для `composite_<класс>` — только крупный мазок и мелкий шум из targets["composite"]."""
    spec = targets["spectrum"]
    if cls.startswith(COMPOSITE):
        if cls[len(COMPOSITE):] not in targets["classes"]:
            raise KeyError("нет класса в art_targets.json: %s" % cls)
        t, color_keys, with_slope = targets["composite"], (), False
    else:
        if cls not in targets["classes"]:
            raise KeyError("нет класса в art_targets.json: %s" % cls)
        t, color_keys, with_slope = targets["classes"][cls], COLOR_KEYS, True
    rows = {k: _row(stats[k], *t[k]) for k in color_keys if k in t}
    if "big" in t:
        rows["big"] = _row(stats["bands"][spec["big_band"]], *t["big"])
        if with_slope:
            rows["slope"] = _row(stats["slope"], *spec["slope"])
    if "fine_max" in t:
        rows["fine"] = _row(stats["bands"][spec["fine_band"]], 0.0, t["fine_max"])
    return rows


def _rel(path: str) -> str:
    """Путь от корня репозитория через `/`; вне репозитория (другой диск) — абсолютный."""
    path = os.path.abspath(path)
    try:
        rel = os.path.relpath(path, ROOT)
    except ValueError:  # Windows: другой диск
        rel = path
    return rel.replace(os.sep, "/")


def _read_json(path: str) -> dict:
    if not os.path.isfile(path):
        raise CheckError("нет файла: %s" % _rel(path))
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def _field(d: dict, key: str, where: str):
    if key not in d:
        raise CheckError("нет поля %s в %s" % (key, where))
    return d[key]


def load_rgba(path: str) -> np.ndarray:
    """Картинка → float32 [h, w, 4], строки сверху вниз, значения байтов как есть (sRGB 0..1)."""
    import bpy  # только в Blender; чистые функции выше от него не зависят
    img = bpy.data.images.load(path, check_existing=False)
    try:
        img.colorspace_settings.name = "Non-Color"  # сырые значения, без преобразования вида
        img.alpha_mode = "CHANNEL_PACKED"  # RGB без домножения на альфу (декали)
        w, h = img.size
        if w == 0 or h == 0:
            raise CheckError("не читается картинка: %s" % _rel(path))
        buf = np.empty(w * h * 4, dtype=np.float32)
        img.pixels.foreach_get(buf)
    finally:
        bpy.data.images.remove(img)
    return buf.reshape(h, w, 4)[::-1]


def check_image(path: str, cls: str, targets: dict, need_source: bool) -> dict:
    side = os.path.splitext(path)[0] + ".json"
    meta = _read_json(side)
    px_per_m = _field(meta, "px_per_m", _rel(side))
    if isinstance(px_per_m, bool) or not isinstance(px_per_m, (int, float)) or px_per_m <= 0:
        raise CheckError("px_per_m должно быть положительным числом в %s" % _rel(side))
    source = meta.get("source")
    gate = not cls.startswith(COMPOSITE)
    if need_source and gate:
        source = str(_field(meta, "source", _rel(side))).replace("\\", "/")
        if not os.path.isfile(os.path.join(ROOT, source)):
            raise CheckError("нет исходника %s (поле source в %s)" % (source, _rel(side)))
    rgba = am.resample_to_density(load_rgba(path), px_per_m, targets["density"]["target_px_per_m"])
    alpha_only = cls in targets["classes"] and targets["classes"][cls].get("alpha_only") is True
    alpha = rgba[..., 3] if alpha_only else None
    stats = am.color_stats(rgba[..., :3], alpha)
    L, _, _ = am.srgb_to_lab(rgba[..., :3])
    stats.update(am.spectrum_stats(L))
    metrics = evaluate(stats, targets, cls)
    return {"path": _rel(path), "class": cls, "px_per_m": px_per_m, "source": source, "gate": gate,
            "stats": stats, "metrics": metrics, "ok": all(m["ok"] for m in metrics.values())}


def check_folder(folder: str, targets: dict, need_source: bool) -> list:
    if not os.path.isdir(folder):
        raise CheckError("нет папки: %s" % folder)
    rows = []
    for cls in sorted(os.listdir(folder)):
        sub = os.path.join(folder, cls)
        if not os.path.isdir(sub):
            continue
        for name in sorted(os.listdir(sub)):
            if name.lower().endswith(IMAGE_EXT):
                rows.append(check_image(os.path.join(sub, name), cls, targets, need_source))
    if not rows:
        raise CheckError("в %s нет картинок в подпапках классов" % folder)
    return rows


def check_manifest(manifest: dict, targets: dict) -> list:
    """Плотность текселей каждого материала каждой детали: modules[].texel_px_per_m = {материал: px/м}."""
    dens = targets["density"]
    rows = []
    for i, mod in enumerate(_field(manifest, "modules", "манифесте")):
        name = _field(mod, "name", "modules[%d]" % i)
        for mat, value in _field(mod, "texel_px_per_m", "modules[%d] (%s)" % (i, name)).items():
            if isinstance(value, bool) or not isinstance(value, (int, float)):
                raise CheckError("texel_px_per_m.%s в modules[%d] (%s) — не число" % (mat, i, name))
            kind = dens["kinds"].get(mat, dens["default_kind"])
            r = _row(value, *dens[kind])
            rows.append({"module": name, "material": mat, "kind": kind, **r})
    return rows


def write_report(base: str, rows: list, manifest_rows: list, targets_path: str) -> None:
    """JSON — полный разбор; TSV — sha256 исходников текстур и того, от чего зависит итог (цели и
    код метрик): правка целей или метрик делает отчёт устаревшим для check_art_report.sh."""
    os.makedirs(os.path.dirname(os.path.abspath(base)), exist_ok=True)
    with open(base + ".json", "w", encoding="utf-8", newline="\n") as f:
        json.dump({"textures": rows, "manifest": manifest_rows}, f, ensure_ascii=False, indent=1)
        f.write("\n")
    by_source = {}
    for r in rows:
        if r["gate"]:
            by_source[r["source"]] = by_source.get(r["source"], True) and r["ok"]
    for dep in (targets_path, am.__file__, __file__):
        by_source[_rel(dep)] = True
    with open(base + ".tsv", "w", encoding="utf-8", newline="\n") as f:
        f.write("path\tsha256\tok\n")
        for src in sorted(by_source):
            with open(os.path.join(ROOT, src), "rb") as s:
                digest = hashlib.file_digest(s, "sha256").hexdigest()
            f.write("%s\t%s\t%s\n" % (src, digest, "ok" if by_source[src] else "fail"))


def print_summary(rows: list, manifest_rows: list) -> None:
    keys = ("L", "chroma", "hue", "contrast", "slope", "big", "fine")
    print("%-5s %-18s %-40s " % ("итог", "класс", "файл") + " ".join("%8s" % k for k in keys))
    for r in rows:
        ms = [r["metrics"].get(k) for k in keys]
        cells = ["%7.3f%s" % (m["value"], "" if m["ok"] else "!") if m else "—" for m in ms]
        mark = "ok" if r["ok"] else ("fail" if r["gate"] else "info")
        print("%-5s %-18s %-40s " % (mark, r["class"], os.path.basename(r["path"])) + " ".join("%8s" % c for c in cells))
    gated = [r for r in rows if r["gate"]]
    if gated:
        med = {k: float(np.median([r["stats"]["bands"][b] if b else r["stats"][k] for r in gated]))
               for k, b in (("big", "128-512"), ("fine", "2-8"), ("L", None))}
        print("медианы по %d текстурам: крупный мазок %.3f, мелкий шум %.3f, L* %.1f"
              % (len(gated), med["big"], med["fine"], med["L"]))
    for m in manifest_rows:
        if not m["ok"]:
            print("fail  плотность %s / %s: %.0f вне %s" % (m["module"], m["material"], m["value"], m["range"]))
    print("('!' — вне цели; «—» — у класса нет цели; info — составной снимок, только отчёт)")


def main(argv: list) -> int:
    ap = argparse.ArgumentParser(prog="art_check.py", description=__doc__.splitlines()[0])
    ap.add_argument("folder")
    ap.add_argument("--targets", default=os.path.join(ROOT, "tools", "art", "art_targets.json"))
    ap.add_argument("--manifest")
    ap.add_argument("--report", help="путь без расширения: пишутся <путь>.json и <путь>.tsv")
    a = ap.parse_args(argv)
    try:
        targets = _read_json(a.targets)
        validate_targets(targets, _rel(a.targets))
        rows = check_folder(os.path.abspath(a.folder), targets, need_source=bool(a.report))
        manifest_rows = check_manifest(_read_json(a.manifest), targets) if a.manifest else []
        if a.report:
            write_report(a.report, rows, manifest_rows, a.targets)
    except (CheckError, KeyError, ValueError, RuntimeError, OSError) as e:  # RuntimeError — bpy не прочёл файл
        print("ошибка: %s" % e, file=sys.stderr)
        return 2
    print_summary(rows, manifest_rows)
    bad = any(r["gate"] and not r["ok"] for r in rows) or any(not m["ok"] for m in manifest_rows)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else sys.argv[1:]))
