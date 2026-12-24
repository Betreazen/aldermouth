"""Texture preparation: resample Poly Haven sets to the kit texel density, bake the colour grade,
and compose the trim sheet from horizontal bands.

Outputs go to tools/blender/facade_kit/_build/textures (regenerated each run). A repainted trim
sheet can be dropped into tools/blender/facade_kit/trim_override/ with the same file names
(KO_Trim_diff.jpg, KO_Trim_nor_gl.jpg, KO_Trim_arm.jpg); it then replaces the generated one.
"""
import os

import bpy
import numpy as np

CHANNELS = ("diff", "nor_gl", "arm")


def _src_path(root, params, src_id, channel):
    s = params["texture_sources"][src_id]
    return os.path.join(root, s["dir"], "%s_%s_%s.jpg" % (src_id, channel, s["res"]))


def _load_rgb(path, size):
    if not os.path.isfile(path):
        raise FileNotFoundError("texture source missing: %s" % path)
    img = bpy.data.images.load(path, check_existing=False)
    img.colorspace_settings.name = "Non-Color"  # raw byte values, no view transform
    if tuple(img.size) != (size, size):
        img.scale(size, size)
    buf = np.empty(size * size * 4, dtype=np.float32)
    img.pixels.foreach_get(buf)
    bpy.data.images.remove(img)
    return buf.reshape(size, size, 4)[:, :, :3].copy()


def _grade(rgb, spec):
    luma = rgb @ np.array([0.2126, 0.7152, 0.0722], dtype=np.float32)
    sat = spec.get("saturation", 1.0)
    out = luma[:, :, None] + (rgb - luma[:, :, None]) * sat
    out = out * np.array(spec.get("tint", [1, 1, 1]), dtype=np.float32) * spec.get("gain", 1.0)
    return np.clip(out, 0.0, 1.0)


def _rot90_normal(nrm):
    """Rotate a tangent-space normal map like np.rot90(axes=(0,1)) on bottom-up rows.

    With rows stored bottom-up that is a clockwise turn: old +X -> new -Y, old +Y -> new +X,
    so the vector becomes (n_y, -n_x).
    """
    rot = np.rot90(nrm, 1, axes=(0, 1)).copy()
    x = rot[:, :, 0] * 2 - 1
    y = rot[:, :, 1] * 2 - 1
    rot[:, :, 0] = (y + 1) / 2
    rot[:, :, 1] = (-x + 1) / 2
    return rot


def _save(rgb, path, quality):
    h, w, _ = rgb.shape
    name = os.path.basename(path)
    img = bpy.data.images.new(name, w, h, alpha=False)
    img.colorspace_settings.name = "Non-Color"
    rgba = np.ones((h, w, 4), dtype=np.float32)
    rgba[:, :, :3] = rgb
    img.pixels.foreach_set(rgba.ravel())
    img.filepath_raw = path
    img.file_format = "JPEG"
    img.save(filepath=path, quality=quality)
    bpy.data.images.remove(img)


def build_tiling(root, params, out_dir):
    """Returns {material: {channel: path}} for tiling materials."""
    tex = params["texel"]
    ppm = tex["px_per_m"]
    q = tex["jpeg_quality"]
    result = {}
    done = set()
    for mat, spec in params["tiling_materials"].items():
        if mat.startswith("_"):
            continue
        paths = {}
        for ch in CHANNELS:
            # only albedo is graded per material; normal/ARM are shared per source (one copy in the GLB)
            size = int(round(spec["tile_m"] * ppm))  # same texel density for every material
            stem = mat if ch == "diff" else "KO_src_%s_%dpx" % (spec["src"], size)
            p = os.path.join(out_dir, "%s_%s.jpg" % (stem, ch))
            if p not in done:
                rgb = _load_rgb(_src_path(root, params, spec["src"], ch), size)
                if ch == "diff":
                    rgb = _grade(rgb, spec)
                _save(rgb, p, q)
                done.add(p)
            paths[ch] = p
        result[mat] = paths
    return result


def build_trim_sheet(root, params, out_dir, override_dir):
    """Compose the trim sheet: each band = source resampled to px_per_m (x src_scale_m), tiled along U."""
    ts = params["trim_sheet"]
    mat = ts["material"]
    if override_dir and all(os.path.isfile(os.path.join(override_dir, "%s_%s.jpg" % (mat, c)))
                            for c in CHANNELS):
        return {mat: {c: os.path.join(override_dir, "%s_%s.jpg" % (mat, c)) for c in CHANNELS}}
    tex = params["texel"]
    sheet = tex["trim_sheet_px"]
    tile = tex["px_per_m"]
    canvases = {c: np.zeros((sheet, sheet, 3), dtype=np.float32) for c in CHANNELS}
    canvases["nor_gl"][:, :] = (0.5, 0.5, 1.0)
    canvases["arm"][:, :] = (1.0, 0.8, 0.0)
    for band in ts["bands"].values():
        r0 = int(round(band["v0"] * sheet))
        r1 = int(round(band["v1"] * sheet))
        rows = r1 - r0
        for ch in CHANNELS:
            src_px = int(round(tile * band.get("src_scale_m", 1.0)))
            if sheet % src_px:
                raise ValueError("band %s: src_scale_m must divide trim_sheet_m" % band["src"])
            rgb = _load_rgb(_src_path(root, params, band["src"], ch), src_px)
            if band.get("rotate90"):
                rgb = _rot90_normal(rgb) if ch == "nor_gl" else np.rot90(rgb, 1, axes=(0, 1)).copy()
            if ch == "diff":
                rgb = _grade(rgb, band)
            strip = np.tile(rgb, (1, sheet // src_px, 1))  # pixel rows are bottom-up in Blender
            take = min(rows, src_px)
            block = strip[:take]
            if take < rows:
                block = np.concatenate([block, strip[: rows - take]], axis=0)
            canvases[ch][r0:r1] = block
    paths = {}
    for ch, rgb in canvases.items():
        p = os.path.join(out_dir, "%s_%s.jpg" % (mat, ch))
        _save(rgb, p, tex["jpeg_quality"])
        paths[ch] = p
    return {mat: paths}
