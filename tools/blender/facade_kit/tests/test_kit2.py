"""Проверки генератора фасадов v2: каталог вставок, откосы, вершинный цвет, бюджеты, плотность.

Работает на сцене после сборки: build_kit2.build(P, out=None) собирает модули без экспорта.
"""
import json
import math
import os
import struct
import tempfile

import build_kit2
from kit_lib import geo, v2_openings

EPS = 0.005
_CACHE = {}


def _kit():
    if not _CACHE:
        P = build_kit2.load_json(build_kit2.PARAMS)
        M = build_kit2.load_json(build_kit2.MODULES)
        built = build_kit2.build(P, M, out=None)
        _CACHE.update(P=P, M=M, by_id={e["id"]: (o, e) for o, e in built})
    return _CACHE["P"], _CACHE["M"], _CACHE["by_id"]


def _verts(obj):
    return [v.co for v in obj.data.vertices]


def _depth(P, row):
    g = P["grid"]
    return g["wall_thickness"] if row["mount"] == "wall" else g["mount_depth"][row["mount"]]


def test_every_catalog_opening_is_built_with_its_size():
    P, M, by_id = _kit()
    for row in M["openings"]:
        assert row["id"] in by_id, "нет вставки %s" % row["id"]
        _, e = by_id[row["id"]]
        assert e["name"] == P["export"]["prefix"] + row["id"]
        assert abs(e["opening_m"][0] - row["w"]) <= EPS and abs(e["opening_m"][1] - row["h"]) <= EPS, row["id"]
        assert e["anchor"] == "opening_bottom_left_on_wall_face", row["id"]


def test_reveal_depth_equals_wall_thickness():
    P, M, by_id = _kit()
    assert abs(P["grid"]["wall_thickness"] - 0.5) <= EPS
    for row in M["openings"]:
        obj, e = by_id[row["id"]]
        T = _depth(P, row)
        assert abs(e["reveal_depth_m"] - T) <= EPS, row["id"]
        if row["reveal"] != "lining":
            continue
        # облицовка откоса лежит на плоскостях x = 0 и x = w и занимает всю глубину [-T; 0] и высоту до пяты
        for x in (0.0, row["w"]):
            inside = [c for c in _verts(obj) if abs(c.x - x) < 1e-4 and c.y < -1e-4]
            assert inside, "%s: нет откоса на x=%.2f" % (row["id"], x)
            assert abs(min(c.y for c in inside) + T) <= EPS, row["id"]
            assert abs(min(c.z for c in inside)) <= EPS and abs(max(c.z for c in inside) - row["h"]) <= EPS, row["id"]
            face = [c for c in _verts(obj) if abs(c.x - x) < 1e-4 and abs(c.y) < 1e-4 and abs(c.z - row["h"]) < 1e-4]
            assert face, "%s: откос не доходит до лица стены на x=%.2f" % (row["id"], x)


def test_nothing_pokes_through_the_back_of_the_wall():
    P, M, by_id = _kit()
    for row in M["openings"]:
        obj, _ = by_id[row["id"]]
        assert min(c.y for c in _verts(obj)) >= -_depth(P, row) - EPS, row["id"]


def test_every_mesh_has_rgba_vertex_color():
    P, _, by_id = _kit()
    name = P["export"]["vertex_color"]
    for mid, (obj, _) in by_id.items():
        attr = obj.data.color_attributes.get(name)
        assert attr is not None, "%s: нет атрибута %s" % (mid, name)
        assert attr.domain == "CORNER" and attr.data_type == "BYTE_COLOR", mid
        assert obj.data.color_attributes.active_color_name == name, mid
        for d in attr.data:
            r, g, b, a = d.color
            assert 0.0 <= min(r, g, b) and max(r, g, b) <= 1.0 + 1e-6 and a < 1e-3, mid


def test_vertex_color_marks_wear_where_the_rules_say():
    _, _, by_id = _kit()

    def channel_max(mid, ch):
        obj, _ = by_id[mid]
        return max(d.color[ch] for d in obj.data.color_attributes.active_color.data)

    assert channel_max("sill_stone_1.1", 0) > 0.0  # грязь на подоконнике
    assert channel_max("window_sash_1.1x2.1", 1) > 0.0  # потёки под перемычкой
    assert channel_max("window_sash_1.1x2.1", 2) > 0.0  # сырость в нижних углах откоса
    assert channel_max("lintel_stone_1.1", 1) < 1e-3  # перемычка над проёмом — без потёков


def test_triangle_budgets():
    P, M, by_id = _kit()
    for row in M["openings"] + M["surrounds"]:
        _, e = by_id[row["id"]]
        budget = P["budgets"][e["budget"]]
        assert 0 < e["tris"] <= budget, "%s: %d треугольников > %d" % (row["id"], e["tris"], budget)


def test_material_count():
    P, _, by_id = _kit()
    lim = P["materials_per_module"]
    glass = P["openings"]["common"]["glass_material"]
    for mid, (obj, e) in by_id.items():
        mats = [m.name for m in obj.data.materials]
        assert mats == e["materials"], mid
        assert e["glazed"] == (glass in mats), mid
        assert len(mats) <= lim[e["material_rule"]], "%s: %s" % (mid, mats)
        assert e["material_rule"] in (("glazed", "plain") if e["family"] == "opening" else lim), mid


def test_trim_texel_density_in_range():
    P, _, by_id = _kit()
    lo, hi = P["texel"]["density_range"]
    for mid, (_, e) in by_id.items():
        for mat, dens in e["texel_px_per_m"].items():
            assert lo <= dens <= hi, "%s / %s: %.0f тексель/м" % (mid, mat, dens)
        if P["trim_sheet"]["material"] in e["materials"]:
            assert P["trim_sheet"]["material"] in e["texel_px_per_m"], mid


def test_surrounds_built_for_every_insert_size():
    _, M, by_id = _kit()
    for row in M["openings"]:
        for fam in row["surrounds"]:
            if fam == "keystone":
                sid = fam
            elif fam in ("surround_stone", "shutter_pair"):
                sid = "%s_%.1fx%.1f" % (fam, row["w"], row["h"])
            else:
                sid = "%s_%.1f" % (fam, row["w"])
            assert sid in by_id, "%s: нет обрамления %s" % (row["id"], sid)


def test_surrounds_stay_on_the_wall_face():
    _, M, by_id = _kit()
    for row in M["surrounds"]:
        obj, e = by_id[row["id"]]
        assert e["family"] == "surround"
        assert min(c.y for c in _verts(obj)) >= -1e-4, "%s заходит в откос" % row["id"]


def test_projection_metadata_matches_geometry():
    P, _, by_id = _kit()
    tol = P["export"]["projection_tol_m"]
    for mid, (obj, e) in by_id.items():
        out = [build_kit2.face_offset(c, e.get("corner")) for c in _verts(obj)]
        assert math.isclose(e["projection_m"], max(0.0, max(out)), abs_tol=1e-3), mid
        proj = [c.z for c, o in zip(_verts(obj), out) if o > tol]
        if proj:
            assert abs(e["projecting_z_m"][0] - min(proj)) < 1e-3 and abs(e["projecting_z_m"][1] - max(proj)) < 1e-3, mid
        else:
            assert e["projecting_z_m"] is None, mid


def test_level_openings_are_covered():
    _, M, _ = _kit()
    for need in M["level_openings"]["sizes"]:
        hits = [r for r in M["openings"] if abs(r["w"] - need["w"]) <= 0.02 and abs(r["h"] - need["h"]) <= 0.02]
        assert hits, "нет вставки для %s %.1f x %.1f" % (need["what"], need["w"], need["h"])


def test_node_names_survive_godot_import():
    P, _, by_id = _kit()
    bad = P["export"]["node_name_invalid"]
    for mid, (_, e) in by_id.items():
        assert not any(ch in e["node"] for ch in bad), mid


def test_wall_inserts_do_not_go_below_the_opening():
    _, M, by_id = _kit()
    for row in M["openings"]:
        if row["mount"] == "wall":
            obj, _ = by_id[row["id"]]
            assert min(c.z for c in _verts(obj)) >= -EPS, row["id"]


def test_flat_strips_face_out_both_ways():
    """Доски без боков (лицо и тыл): лицо смотрит в +Y, тыл в -Y, не наугад."""
    P, _, _ = _kit()
    k = v2_openings.Kit(P)
    mb = geo.MeshBuilder("strips_probe", build_kit2.kit_context(P))
    with k.part(mb, v2_openings.WOOD, "z", closed=False) as p:
        v2_openings.strips(p, 0.0, 1.3, 0.0, 1.0, -0.06, 0.0, k.span(v2_openings.WOOD))
    mb.bm.normal_update()
    faces = list(mb.bm.faces)
    assert len(faces) == 2 * math.ceil(1.3 / k.span(v2_openings.WOOD))
    for f in faces:
        y = f.calc_center_median().y
        assert (f.normal.y > 0.99) if y > -0.03 else (f.normal.y < -0.99), "грань на y=%.3f смотрит не туда" % y
    mb.bm.free()


def test_door_panels_face_the_street():
    """Лицо филёнки (самая передняя грань в зоне филёнки) смотрит наружу, в +Y."""
    P, _, by_id = _kit()
    D = P["openings"]["door_panel"]
    obj, _ = by_id["door_panel_1.4x2.4"]
    front_y = D["frame_y"] + D["leaf_d"] / 2 - D["panel_recess"]
    hits = [p for p in obj.data.polygons if abs(p.center.y - front_y) < 0.004 and abs(p.normal.y) > 0.9]
    assert hits and all(p.normal.y > 0 for p in hits)


def test_rules_reject_over_budget_and_extra_materials():
    P, _, _ = _kit()
    base = {"name": "KF_probe", "budget": "surround", "budget_tris": P["budgets"]["surround"], "tris": 1,
            "material_rule": "plain", "materials": ["KF_Trim"]}
    for bad in ({"tris": P["budgets"]["surround"] + 1}, {"materials": ["KF_Trim", "KF_Brick_Red"]}):
        try:
            build_kit2.check_rules(P, dict(base, **bad))
        except build_kit2.KitError:
            continue
        raise AssertionError("check_rules пропустил %s" % bad)
    build_kit2.check_rules(P, base)


def _glb_bytes(doc):
    js = json.dumps(doc).encode()
    js += b" " * (-len(js) % 4)
    return struct.pack("<4sII", b"glTF", 2, 20 + len(js)) + struct.pack("<I4s", len(js), b"JSON") + js


def test_glb_without_vertex_color_is_rejected():
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "probe.glb")
        with open(path, "wb") as fh:
            fh.write(_glb_bytes({"meshes": [{"name": "m", "primitives": [{"attributes": {"POSITION": 0}}]}]}))
        try:
            build_kit2.check_glb_colors(path, 1)
        except build_kit2.KitError:
            return
    raise AssertionError("GLB без COLOR_0 прошёл проверку")


def test_export_writes_vertex_colors():
    P, _, by_id = _kit()
    with tempfile.TemporaryDirectory() as d:
        path = os.path.join(d, "kit.glb")
        build_kit2.export_glb(P, [o for o, _ in by_id.values()], path)  # внутри — check_glb_colors
        assert os.path.getsize(path) > 0 and not os.path.exists(path + ".tmp.glb")
