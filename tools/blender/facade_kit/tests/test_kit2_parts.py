"""Проверки генератора фасадов v2: погонные детали, углы, ярусы, кровельная мелочь, навесное.

Сцена — та же, что у test_kit2 (общий кэш _kit: модули собираются один раз).
"""
import math

from test_kit2 import _kit, _verts

TOL = 0.002
PART_SECTIONS = ("trims", "roof_parts", "details")
FLAT_PREFIXES = ("string_course_flat_", "drainpipe_flat_", "sill_flat_", "tie_plate_", "rust_band_", "rust_voussoir_",
                 "shutter_pair_")


def _rows(M, *sections):
    return [r for s in sections for r in M[s]]


def test_every_part_row_is_built():
    _, M, by_id = _kit()
    for row in _rows(M, *PART_SECTIONS):
        assert row["id"] in by_id, "нет модуля %s" % row["id"]


def test_part_budgets_scale_with_length():
    P, M, by_id = _kit()
    for row in _rows(M, "openings", "surrounds", *PART_SECTIONS):
        _, e = by_id[row["id"]]
        base = P["budgets"][row["budget"]]
        length = (e["run_m"] or e["stack_h_m"] or 1.0) if row["budget"].endswith("_per_m") else 1.0
        assert e["budget_tris"] == round(base * length), row["id"]
        assert 0 < e["tris"] <= e["budget_tris"], "%s: %d треугольников > %d" % (row["id"], e["tris"], e["budget_tris"])


def test_runs_have_their_length_and_clean_ends():
    _, M, by_id = _kit()
    for row in _rows(M, *PART_SECTIONS):
        if "run" not in row:
            continue
        obj, e = by_id[row["id"]]
        L = row["run"]
        assert e["run_m"] == L, row["id"]
        xs = [c.x for c in _verts(obj)]
        assert abs(min(xs)) <= TOL and abs(max(xs) - L) <= TOL, "%s: X %.3f..%.3f, длина %s" % (row["id"], min(xs), max(xs), L)


def _section(obj, axis, value, keep=lambda c: True):
    """Точки (поперёк, z) вершин в плоскости axis = value."""
    other = {"x": 1, "y": 0}[axis]
    a = {"x": 0, "y": 1}[axis]
    return [(c[other], c.z) for c in _verts(obj) if abs(c[a] - value) < 1e-4 and keep(c)]


def _same_points(a, b, what):
    assert a and b, "%s: пустое сечение" % what
    for p in a:
        assert min(math.dist(p, q) for q in b) <= TOL, "%s: точка %s без пары" % (what, p)
    for q in b:
        assert min(math.dist(p, q) for p in a) <= TOL, "%s: точка %s без пары" % (what, q)


def test_profile_run_joints_line_up_without_gap():
    """Сечение в начале прогона совпадает с сечением в конце: следующий прогон встаёт без щели."""
    _, M, by_id = _kit()
    for row in _rows(M, *PART_SECTIONS):
        if row["builder"] != "profile_run":
            continue
        obj, _ = by_id[row["id"]]
        _same_points(_section(obj, "x", 0.0), _section(obj, "x", float(row["run"])), row["id"])


def test_corner_sections_match_their_runs():
    """Каждая половина угла на своей ноге совпадает с сечением прогона той же серии; вынос угла — не больше профиля."""
    P, M, by_id = _kit()
    runs = {r["profile"]: r for r in M["trims"] if r["builder"] == "profile_run"}
    for row in M["trims"]:
        if row["builder"] != "profile_corner":
            continue
        obj, e = by_id[row["id"]]
        run_obj, _ = by_id[runs[row["profile"]]["id"]]
        assert e["anchor"] == "corner_on_wall_face" and e["corner"] == row["corner"], row["id"]
        leg = e["corner_leg_m"]
        assert leg is not None and leg > 0, row["id"]
        run_sec = _section(run_obj, "x", 0.0)
        front = _section(obj, "x", leg)
        if row["corner"] == "out":
            side = [(-u, z) for (u, z) in _section(obj, "y", -leg)]
        else:
            side = _section(obj, "y", leg)
        prof_proj = max(y for y, _ in P["trims"]["profiles"][row["profile"]]["pts"])
        assert e["projection_m"] <= prof_proj + 1e-4, "%s: вынос %.3f > профиля %.3f" % (row["id"], e["projection_m"], prof_proj)
        _same_points(front, run_sec, row["id"] + " (фасад)")
        _same_points(side, run_sec, row["id"] + " (торец)")


def test_stack_tiers_have_their_height():
    _, M, by_id = _kit()
    stacks = [r for r in _rows(M, *PART_SECTIONS) if by_id[r["id"]][1]["stack_h_m"] is not None]
    assert {r["series"] for r in stacks} >= {"quoin", "pilaster", "column_iron", "column_iron_half", "drainpipe",
                                             "drainpipe_flat"}
    for row in stacks:
        obj, e = by_id[row["id"]]
        zs = [c.z for c in _verts(obj)]
        assert abs(min(zs)) <= TOL and abs(max(zs) - e["stack_h_m"]) <= TOL, \
            "%s: Z %.3f..%.3f, ярус %.3f" % (row["id"], min(zs), max(zs), e["stack_h_m"])
        assert e["tier"] == row["tier"], row["id"]


def test_corner_pieces_carry_corner_metadata():
    _, M, by_id = _kit()
    for row in _rows(M, *PART_SECTIONS):
        if "corner" in row:
            _, e = by_id[row["id"]]
            assert e["anchor"] == "corner_on_wall_face" and e["corner"] == row["corner"], row["id"]


def test_shallow_cornice_is_shallow_and_flat_on_top():
    P, M, by_id = _kit()
    lim = P["trims"]["limits"]["shallow_max_proj_m"]
    rows = [r for r in M["trims"] if r["series"] == "cornice_shallow"]
    assert len(rows) == 4
    for row in rows:
        obj, e = by_id[row["id"]]
        assert e["projection_m"] <= lim, "%s: вынос %.3f" % (row["id"], e["projection_m"])
        top = e["top_m"]
        upper = [c.z for c in _verts(obj) if c.z > top - 0.01]
        assert all(abs(z - top) <= TOL for z in upper), "%s: верх не горизонтален" % row["id"]


def test_half_column_hugs_the_wall():
    P, M, by_id = _kit()
    lim = P["trims"]["limits"]["shallow_max_proj_m"]
    for row in M["trims"]:
        if row["series"] == "column_iron_half":
            assert by_id[row["id"]][1]["projection_m"] <= lim, row["id"]
        if row["series"] == "column_iron":
            assert by_id[row["id"]][1]["projection_m"] > lim, row["id"]  # отдельная колонна стоит перед стеной


def test_flat_variants_fit_the_sightline_rule():
    """Линия взгляда (план): на высоте 1,5–5 м выступ ≤ 0,05 — у тяги, водостока, подоконника, анкеров, руста, ставен."""
    P, M, by_id = _kit()
    lim = P["trims"]["limits"]["flat_max_proj_m"]
    flat = [mid for mid in by_id if mid.startswith(FLAT_PREFIXES)]
    for prefix in FLAT_PREFIXES:
        assert any(m.startswith(prefix) for m in flat), "нет плоского варианта %s" % prefix
    for mid in flat:
        assert by_id[mid][1]["projection_m"] <= lim, "%s: вынос %.3f" % (mid, by_id[mid][1]["projection_m"])


def test_dresser_fields_are_filled():
    _, M, by_id = _kit()
    for row in _rows(M, *PART_SECTIONS):
        _, e = by_id[row["id"]]
        for key in ("projection_m", "x_extent_m", "top_m", "bottom_m", "anchor", "series", "tier", "corner",
                    "corner_leg_m", "style_material", "run_m", "stack_h_m"):
            assert key in e, "%s: нет поля %s" % (row["id"], key)
        if "run" in row:
            assert e["run_m"] == row["run"], row["id"]
        assert e["series"] == row.get("series"), row["id"]


def test_balcony_depth_comes_from_the_registry():
    P, M, by_id = _kit()
    inset = P["details"]["balcony"]["edge_inset"]
    rows = [r for r in M["details"] if r["builder"] == "balcony"]
    assert {r["depth"] for r in rows} >= {1.5, 2.0, 2.5}
    for row in rows:
        obj, e = by_id[row["id"]]
        assert abs(e["projection_m"] - row["depth"]) <= inset, "%s: вынос %.3f" % (row["id"], e["projection_m"])
        assert abs(e["x_extent_m"][0]) <= TOL + inset and abs(e["x_extent_m"][1] - row["w"]) <= TOL + inset, row["id"]


def test_hoist_beam_is_centred_over_its_opening():
    P, M, by_id = _kit()
    row = next(r for r in M["details"] if r["id"] == "hoist_beam")
    loading = next(r for r in M["openings"] if r["builder"] == "loading")
    assert row["w"] == loading["w"]
    _, e = by_id["hoist_beam"]
    x0, x1 = e["x_extent_m"]
    jitter = P["irregularity"]["jitter_m"] * P["details"]["common"]["jitter"]
    assert abs((x0 + x1) / 2 - row["w"] / 2) <= jitter and e["bottom_m"] < 0.0 < e["top_m"]


def test_chimney_uses_soot_brick_and_trim():
    P, M, by_id = _kit()
    for row in M["roof_parts"]:
        if row["builder"] == "chimney":
            _, e = by_id[row["id"]]
            assert e["materials"] == [P["roof_parts"]["chimney"]["material"], P["trim_sheet"]["material"]], row["id"]


def test_wear_colors_on_new_parts():
    _, _, by_id = _kit()

    def channel_max(mid, ch):
        obj, _ = by_id[mid]
        return max(d.color[ch] for d in obj.data.color_attributes.active_color.data)

    assert channel_max("plinth_2", 0) > 0.0 and channel_max("plinth_2", 2) > 0.0  # грязь и сырость у земли
    assert channel_max("drain_shoe", 0) > 0.0
    shoe, _ = by_id["drain_shoe"]
    assert abs(min(c.z for c in _verts(shoe))) <= TOL  # башмак стоит на земле
    assert channel_max("tie_plate_round", 1) > 0.0  # ржавые потёки под анкером
    assert channel_max("balcony_iron_2x2.0", 1) > 0.0
    assert channel_max("string_course_2", 1) < 1e-3  # тяга без потёков на себе


def test_style_material_slots():
    _, M, by_id = _kit()
    assert by_id["parapet_2"][1]["style_material"] == "wall"
    assert by_id["plinth_1"][1]["style_material"] == "plinth"
    assert by_id["string_course_1"][1]["style_material"] is None
