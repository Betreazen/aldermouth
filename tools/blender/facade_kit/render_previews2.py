"""Превью набора фасадов v2: каталог вставок, каталог деталей и образцовый дом.

    tools/blender/facade_kit/run_locked.sh render2 [out_dir] [shots]
    blender --background --factory-startup --python-exit-code 1 --python render_previews2.py -- --out <dir> \
        --shots catalog_openings,catalog,sample_house

Кадры: catalog_openings — вставки в стене; catalog — все детали по листам (preview.catalog.sheets) перед
стеной-заглушкой; sample_house — образцовый дом по правилам одевальщика (preview.sample_house), ночной свет.

Модули собираются заново (build_kit2.build без экспорта). Стена-заглушка — тот же geo.Part.wall_grid,
отверстия чуть шире проёма, чтобы её откосы не мерцали с облицовкой вставок. Кадр «catalog_openings»
пишет два файла: двери и ворота (с люками на земле) и окна; на вставку надето первое обрамление и подоконник.
"""
import math
import os
import sys

import bpy
from mathutils import Euler, Vector

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import build_kit2  # noqa: E402
from kit_lib import geo  # noqa: E402



def args() -> dict:
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    o = {"out": os.path.join(HERE, "_build", "shots"), "shots": "catalog_openings"}
    for i in range(0, len(argv), 2):
        o[argv[i].lstrip("-")] = argv[i + 1]
    unknown = [s for s in o["shots"].split(",") if s not in SHOTS]
    if unknown:
        raise SystemExit("неизвестные кадры %s; есть: %s" % (unknown, ", ".join(SHOTS)))
    return o


def place(src, loc, rot=(0.0, 0.0, 0.0)):
    o = src.copy()
    o.hide_render = False
    o.location = loc
    o.rotation_euler = rot
    bpy.context.scene.collection.objects.link(o)
    return o


def wall_with_holes(P, ctx, mats, holes, W, H, name):
    mb = geo.MeshBuilder(name, ctx)
    with mb.part("KF_Brick_Red", ("box",)) as p:
        p.wall_grid(W, H, P["grid"]["wall_thickness"], holes)
    mesh = bpy.data.meshes.new(name)
    mb.bm.to_mesh(mesh)
    mb.bm.free()
    mesh.materials.append(mats["KF_Brick_Red"])
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(obj)
    return obj


def lay_row(P, ctx, mats, objs, entries, rows, sill_z, name):
    """Ставит вставки в ряд вдоль X, режет под них стену и надевает первое обрамление каждой ширины."""
    pv = P["preview"]
    pad = pv["hole_pad_m"]
    x = pv["wall_margin_m"]
    holes = []
    for row in rows:
        e = entries[row["id"]]
        w, h = e["opening_m"]
        rise = e["arch_rise_m"] or 0.0
        z = sill_z(row)
        place(objs[row["id"]], (x, 0.0, z))
        hole = dict(x0=x - pad, x1=x + w + pad, z0=max(z - pad, 0.0), z1=z + h)
        if rise:
            hole.update(rise=rise, zt=z + h + rise + pad)
        holes.append(hole)
        fams = row["surrounds"][:1] + [f for f in row["surrounds"][1:] if f == "sill_stone"]
        for fam in fams:
            sid = "%s_%.1fx%.1f" % (fam, w, h) if fam == "surround_stone" else "%s_%.1f" % (fam, w)
            if sid in objs:
                top = entries[sid]["anchor"] != "opening_bottom_left_on_wall_face"
                place(objs[sid], (x, 0.0, z + (h if top else 0.0)))
        x += w + pv["gap_m"]
    W = x - pv["gap_m"] + pv["wall_margin_m"]
    wall_with_holes(P, ctx, mats, holes, W, pv["wall_h_m"], name)
    return W


def setup(P):
    pv = P["preview"]
    sc = bpy.context.scene
    sc.render.engine = "BLENDER_EEVEE"
    sc.eevee.taa_render_samples = pv["eevee_samples"]
    sc.render.resolution_x, sc.render.resolution_y = pv["resolution"]
    sc.render.image_settings.file_format = "PNG"
    sc.view_settings.view_transform = "AgX"
    sc.view_settings.exposure = pv["exposure"]
    world = bpy.data.worlds.new("Catalog")
    world.use_nodes = True
    world.node_tree.nodes["Background"].inputs["Strength"].default_value = pv["world_strength"]
    sc.world = world
    sun = bpy.data.objects.new("Sun", bpy.data.lights.new("Sun", "SUN"))
    sun.data.energy = pv["sun_strength"]
    sun.rotation_euler = [math.radians(a) for a in pv["sun_angle_deg"]]
    sc.collection.objects.link(sun)
    ground = bpy.data.meshes.new("Ground")
    x0, y0, x1, y1 = pv["ground_rect_m"]
    ground.from_pydata([(x0, y0, 0), (x1, y0, 0), (x1, y1, 0), (x0, y1, 0)], [], [(0, 1, 2, 3)])
    sc.collection.objects.link(bpy.data.objects.new("Ground", ground))


def shoot(P, out, name, W, H):
    sc = bpy.context.scene
    cam = bpy.data.objects.new("Cam_" + name, bpy.data.cameras.new("Cam_" + name))
    cam.data.type = "ORTHO"
    pv = P["preview"]
    rx, ry = sc.render.resolution_x, sc.render.resolution_y
    cam.data.ortho_scale = max(W, H * rx / ry) * pv["ortho_margin"]
    rot = Euler([math.radians(a) for a in pv["camera_euler_deg"]])
    cam.rotation_euler = rot
    fwd = rot.to_matrix() @ Vector((0.0, 0.0, -1.0))
    cam.location = Vector((W / 2, 0.0, H / 2)) - fwd * pv["camera_dist_m"]
    sc.collection.objects.link(cam)
    sc.camera = cam
    sc.render.filepath = os.path.join(out, name + ".png")
    bpy.ops.render.render(write_still=True)
    print("[preview2] записан", sc.render.filepath)


def catalog_openings(P, M, out):
    built = build_kit2.build(P, M, out=None)
    objs = {e["id"]: o for o, e in built}
    entries = {e["id"]: e for _, e in built}
    for o in objs.values():
        o.hide_render = True  # исходники; в кадре — копии
    setup(P)
    walls = [r for r in M["openings"] if r["mount"] == "wall"]
    doors = [r for r in walls if r["budget"] != "window"]
    windows = [r for r in walls if r["budget"] == "window"]
    H = P["preview"]["wall_h_m"]
    # двери и ворота — от земли; на земле перед стеной — люки (+Y модуля -> вверх)
    W = lay_row(P, build_kit2.kit_context(P), build_kit2.make_materials(P), objs, entries, doors,
                lambda r: 0.0, "WallDoors")
    hr = P["preview"]["hatch_row"]
    x = hr["x0"]
    for r in M["openings"]:
        if r["mount"] != "wall":
            place(objs[r["id"]], (x, hr["y"], 0.0), (math.radians(90), 0.0, 0.0))
            x += r["w"] + hr["gap"]
    shoot(P, out, "catalog_openings_doors", W, H)
    for o in list(bpy.context.scene.collection.objects):
        if o.type == "MESH" and o.name not in ("Ground",):
            bpy.data.objects.remove(o)
    sill = P["preview"]["window_sill_m"]
    W = lay_row(P, build_kit2.kit_context(P), build_kit2.make_materials(P), objs, entries, windows,
                lambda r: sill, "WallWindows")
    shoot(P, out, "catalog_openings_windows", W, H)


def _clear_copies():
    for o in list(bpy.context.scene.collection.objects):
        if o.type == "MESH" and o.name != "Ground":
            bpy.data.objects.remove(o)


def _built(P, M):
    built = build_kit2.build(P, M, out=None)
    for o, _ in built:
        o.hide_render = True  # исходники; в кадре — копии
    return {e["id"]: o for o, e in built}, {e["id"]: e for _, e in built}


def catalog(P, M, out):
    """Все детали по листам: рядами перед стеной-заглушкой, каждая — своей привязкой на лице стены."""
    objs, entries = _built(P, M)
    setup(P)
    cv = P["preview"]["catalog"]
    ctx, mats = build_kit2.kit_context(P), build_kit2.make_materials(P)
    for sheet, sections in cv["sheets"].items():
        _clear_copies()
        x, z, row_h, W = cv["margin_m"], cv["margin_m"], 0.0, 0.0
        for row in [r for s in sections for r in M[s]]:
            e = entries[row["id"]]
            (x0, x1), b, t = e["x_extent_m"], e["bottom_m"], e["top_m"]
            if x + x1 - x0 > cv["row_w_m"] and x > cv["margin_m"]:
                x, z, row_h = cv["margin_m"], z + row_h + cv["row_gap_m"], 0.0
            # кровельные детали (тело трубы уходит в -Y от начала) выдвигаются перед стеной каталога
            y = -min(v.co.y for v in objs[row["id"]].data.vertices) if e["mount"] == "roof" else 0.0
            place(objs[row["id"]], (x - x0, y, z - b))
            x += x1 - x0 + cv["gap_m"]
            W, row_h = max(W, x), max(row_h, t - b)
        H = z + row_h + cv["margin_m"]
        wall_with_holes(P, ctx, mats, [], W, H, "Wall_" + sheet)
        shoot(P, out, sheet, W, H)


class House:
    """Образцовый дом: фасад вдоль +X (лицо Y=0), левый торец — плоскость X=0 (лицо в -X), идёт в -Y."""

    def __init__(self, P, objs, entries):
        self.P, self.objs, self.entries = P, objs, entries
        self.H = P["preview"]["sample_house"]

    def put(self, mid, loc, rot_z=0.0, scale=(1.0, 1.0, 1.0)):
        o = place(self.objs[mid], loc, (0.0, 0.0, rot_z))
        o.scale = scale
        return o

    def series(self, name, key):
        return {e[key]: mid for mid, e in self.entries.items() if e["series"] == name and e[key] is not None}

    def run(self, name, z, face, a, b):
        """Прогоны серии name от a до b вдоль грани (крупные первыми, последний подгоняется масштабом по X)."""
        runs = self.series(name, "run_m")
        lens, rem, pieces = sorted(runs, reverse=True), b - a, []
        while rem > 1e-6:
            pick = next((L for L in lens if L <= rem + 0.08 * L), lens[-1])
            pieces.append(pick)
            rem -= pick
        k, pos = (b - a) / sum(pieces), a
        for L in pieces:
            loc = (pos, 0.0, z) if face == "front" else (0.0, pos, z)
            self.put(runs[L], loc, 0.0 if face == "front" else math.pi / 2, (k, 1.0, 1.0))
            pos += L * k

    def ring(self, name, z):
        """Серия вокруг угла: угол и прогоны по фасаду и по торцу от ноги угла."""
        corner = self.series(name, "corner")["out"]
        leg = self.entries[corner]["corner_leg_m"]
        self.put(corner, (0.0, 0.0, z))
        self.run(name, z, "front", leg, self.H["width_m"])
        self.run(name, z, "side", -self.H["depth_m"], -leg)

    def quoins(self, z0, z1):
        courses = self.series(self.H["quoin"], "tier")
        step = self.entries[courses["course_a"]]["stack_h_m"]
        n = max(1, round((z1 - z0) / step))
        k = (z1 - z0) / (n * step)
        for i in range(n):
            self.put(courses["course_a" if i % 2 == 0 else "course_b"], (0.0, 0.0, z0 + i * step * k), 0.0, (1.0, 1.0, k))

    def surround_id(self, fam, w, h):
        for sid in ("%s_%.1fx%.1f" % (fam, w, h), "%s_%.1f" % (fam, w), fam):
            if sid in self.entries:
                return sid
        raise KeyError("нет обрамления %s для %.1f x %.1f" % (fam, w, h))

    def opening(self, mid, fams, x, z):
        w, h = self.entries[mid]["opening_m"]
        self.put(mid, (x, 0.0, z))
        for fam in fams:
            sid = self.surround_id(fam, w, h)
            anchor = self.entries[sid]["anchor"]
            dx = w / 2 if anchor == "opening_top_center_on_wall_face" else 0.0
            dz = h if anchor.startswith("opening_top") else 0.0
            self.put(sid, (x + dx, 0.0, z + dz))
        pad = self.P["preview"]["hole_pad_m"]
        return dict(x0=x - pad, x1=x + w + pad, z0=max(z - pad, 0.0), z1=z + h + pad)


def _night(P, hs):
    sc = bpy.context.scene
    n = hs["night"]
    sc.render.resolution_x, sc.render.resolution_y = hs["resolution"]
    sc.eevee.taa_render_samples = hs["eevee_samples"]
    sc.view_settings.exposure = n["exposure"]
    bg = sc.world.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (*n["world_color"], 1.0)
    bg.inputs["Strength"].default_value = 1.0
    sun = bpy.data.objects["Sun"]
    sun.data.energy, sun.data.color = n["moon_strength"], n["moon_color"]
    sun.rotation_euler = [math.radians(a) for a in n["moon_angle_deg"]]
    for i, loc in enumerate(n["lamps"]):
        lamp = bpy.data.objects.new("Lamp%d" % i, bpy.data.lights.new("Lamp%d" % i, "POINT"))
        lamp.data.energy, lamp.data.color = n["lamp_power_w"], n["lamp_color"]
        lamp.location = loc
        sc.collection.objects.link(lamp)


def sample_house(P, M, out):
    """Образцовый дом 4,5 + 3,3 + 3,3 из тех же правил, что у одевальщика: цоколь, руст угла, тяги, карниз,
    парапет, вставки с обрамлениями, балкон, анкеры, водосток, труба."""
    objs, entries = _built(P, M)
    setup(P)
    hs = P["preview"]["sample_house"]
    house = House(P, objs, entries)
    W, D = hs["width_m"], hs["depth_m"]
    levels = [sum(hs["levels_m"][:i]) for i in range(len(hs["levels_m"]) + 1)]
    top = levels[-1]
    cornice_corner = house.series(hs["cornice"], "corner")["out"]
    wall_h = top + entries[cornice_corner]["top_m"]
    holes = []
    for i, st in enumerate(hs["storeys"]):
        for b, mid in enumerate(st["bays"]):
            w, h = entries[mid]["opening_m"]
            z = levels[i] + (0.0 if entries[mid]["budget"] == "door" else st["sill_m"])
            holes.append(house.opening(mid, st["surrounds"].get(mid, []), hs["bay_m"] * (b + 0.5) - w / 2, z))
    ctx, mats = build_kit2.kit_context(P), build_kit2.make_materials(P)
    wall_with_holes(P, ctx, mats, holes, W, wall_h, "HouseFront")
    side = wall_with_holes(P, ctx, mats, [], D, wall_h, "HouseSide")
    side.location, side.rotation_euler = (0.0, -D, 0.0), (0.0, 0.0, math.pi / 2)
    house.ring(hs["plinth"], 0.0)
    for z in levels[1:-1]:
        house.ring(hs["string_course"], z)
    house.ring(hs["cornice"], top)
    house.ring(hs["parapet"], wall_h)
    house.quoins(hs["quoin_from_m"], top)
    bal = hs["balcony"]
    bw = entries[bal["module"]]["x_extent_m"]
    house.put(bal["module"], (hs["bay_m"] * (bal["bay"] + 0.5) - (bw[0] + bw[1]) / 2, 0.0, levels[bal["storey"]]))
    tp = hs["tie_plates"]
    for i in tp["storeys"]:
        for b in range(1, len(hs["storeys"][i]["bays"])):
            house.put(tp["module"], (hs["bay_m"] * b, 0.0, levels[i] + tp["z_m"]))
    dr = hs["drain"]
    shoe_h = entries[dr["shoe"]]["top_m"]
    hopper_h = entries[dr["hopper"]]["top_m"]
    house.put(dr["shoe"], (dr["x_m"], 0.0, 0.0))
    step = entries[dr["pipe"]]["stack_h_m"]
    n = max(1, round((top - hopper_h - shoe_h) / step))
    k = (top - hopper_h - shoe_h) / (n * step)
    for i in range(n):
        house.put(dr["pipe"], (dr["x_m"], 0.0, shoe_h + i * step * k), 0.0, (1.0, 1.0, k))
    house.put(dr["hopper"], (dr["x_m"], 0.0, top - hopper_h))
    ch = hs["chimney"]
    house.put(ch["module"], (ch["at_m"][0], ch["at_m"][1], wall_h))
    _night(P, hs)
    sc = bpy.context.scene
    cam = bpy.data.objects.new("Cam_house", bpy.data.cameras.new("Cam_house"))
    cam.data.lens = hs["lens_mm"]
    cam.location = hs["camera_loc"]
    cam.rotation_euler = (Vector(hs["camera_target"]) - Vector(hs["camera_loc"])).to_track_quat("-Z", "Y").to_euler()
    sc.collection.objects.link(cam)
    sc.camera = cam
    sc.render.filepath = os.path.join(out, "sample_house.png")
    bpy.ops.render.render(write_still=True)
    print("[preview2] записан", sc.render.filepath)


SHOTS = {"catalog_openings": catalog_openings, "catalog": catalog, "sample_house": sample_house}


def main():
    o = args()
    P = build_kit2.load_json(build_kit2.PARAMS)
    M = build_kit2.load_json(build_kit2.MODULES)
    os.makedirs(o["out"], exist_ok=True)
    for name in o["shots"].split(","):
        SHOTS[name](P, M, o["out"])


main()
