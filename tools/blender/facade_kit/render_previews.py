"""Assemble sample buildings from the built kit and render night previews.

Run after build_kit.py (it saves _build/kit.blend), under the machine's heavy lock:
    tools/blender/facade_kit/run_locked.sh render
or directly:
    blender --background tools/blender/facade_kit/_build/kit.blend \
        --python tools/blender/facade_kit/render_previews.py -- --out <dir> [--engine EEVEE|CYCLES] [--shots a,b]

Buildings are assembled exactly the way a level would place modules (instances of the kit
meshes, 2 m / 3 m grid, rotations in 90 deg steps), so the previews double as an assembly test.
"""
import json
import math
import os
import sys

import bpy
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))


def args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    o = {"out": os.path.join(HERE, "_build", "shots"), "engine": "EEVEE", "shots": None, "scale": "100"}
    for i in range(0, len(argv), 2):
        key = argv[i].lstrip("-")
        o[key] = argv[i + 1]
    if o["shots"]:
        o["shots"] = o["shots"].split(",")
    return o


with open(os.path.join(HERE, "kit_params.json"), encoding="utf-8") as fh:
    P = json.load(fh)
G = P["grid"]
W, H, T = G["module_w"], G["storey_h"], G["wall_t"]
DEPTH = G["building_depth"]
ROOF = P["roof"]
RISE = ROOF["plate_h"] + ROOF["half_span"] * math.tan(math.radians(ROOF["pitch_deg"]))


class Assembler:
    def __init__(self, coll_name):
        self.coll = bpy.data.collections.new(coll_name)
        bpy.context.scene.collection.children.link(self.coll)

    def put(self, name, x, y, z, rot=0.0):
        src = bpy.data.objects.get("KO_" + name)
        if src is None:
            raise KeyError("kit module missing: KO_" + name)
        o = src.copy()
        o.location = (x, y, z)
        o.rotation_euler = (0.0, 0.0, math.radians(rot))
        self.coll.objects.link(o)
        return o

    # facade helpers --------------------------------------------------
    def front(self, x0, z, names, y=0.0):
        """Row of bays along +X on the front (faces +Y)."""
        x = x0
        for n in names:
            if n:
                self.put(n, x, y, z)
            x += 4.0 if n and "_4x3" in n else W
        return x

    def side_left(self, x, y_front, z, names):
        """Bays on the left side wall (faces -X), listed from front to back."""
        for k, n in enumerate(names):
            if n:
                self.put(n, x, y_front - (k + 1) * W, z, rot=90)

    def side_right(self, x, y_front, z, names):
        """Bays on the right side wall (faces +X), listed from front to back."""
        for k, n in enumerate(names):
            if n:
                self.put(n, x, y_front - k * W, z, rot=-90)

    def back(self, x0, y_back, z, names):
        for k, n in enumerate(names):
            if n:
                self.put(n, x0 + (k + 1) * W, y_back, z, rot=180)

    def roof(self, x0, bays, z, y_front=0.0):
        for k in range(bays):
            self.put("roof_slate_2", x0 + k * W, y_front, z)
            self.put("roof_slate_2", x0 + (k + 1) * W, y_front - DEPTH, z, rot=180)


# ------------------------------------------------------------------ buildings
def tenement(a, x0):
    """Edinburgh-style land: 5 storeys, harled front, rubble sides, crow-stepped gables, oriel."""
    n_st = 5
    for s in range(n_st):
        z = s * H
        if s == 0:
            row = ["window_tenement_harl_2x3", "door_townhouse_stucco_2x3", "window_tenement_harl_2x3"]
        elif s == 2:
            row = ["window_tenement_harl_2x3", "wall_harl_2x3", "window_tenement_harl_2x3"]
        else:
            row = ["window_tenement_harl_2x3"] * 3
        a.front(x0, z, row)
        a.side_left(x0, 0.0, z, ["wall_rubble_2x3"] * 3)
        a.side_right(x0 + 6, 0.0, z, ["wall_rubble_2x3", "window_tenement_harl_2x3", "wall_rubble_2x3"]
                     if s in (1, 3) else ["wall_rubble_2x3"] * 3)
        a.back(x0, -DEPTH, z, ["wall_rubble_2x3"] * 3)
        a.put("corner_quoins_outer_3", x0, 0.0, z)
        a.put("corner_quoins_outer_3", x0 + 6, 0.0, z, rot=-90)
    a.put("oriel_2x3", x0 + 2, 0.0, 2 * H)
    for k in range(3):
        a.put("plinth_2", x0 + k * W, 0.0, 0.0)
        a.put("string_course_2", x0 + k * W, 0.0, H)
        a.put("string_course_2", x0 + k * W, 0.0, n_st * H - 0.12)
    a.put("plinth_corner", x0, 0.0, 0.0)
    a.put("plinth_corner", x0 + 6, 0.0, 0.0, rot=-90)
    a.put("string_course_corner", x0, 0.0, H)
    a.put("string_course_corner", x0 + 6, 0.0, H, rot=-90)
    zt = n_st * H
    a.roof(x0, 3, zt)
    a.put("gable_crowstep_rubble", x0, -DEPTH, zt, rot=90)
    a.put("gable_crowstep_rubble", x0 + 6, 0.0, zt, rot=-90)
    ztop = zt + RISE
    a.put("chimney_cluster", x0 - 0.1, -DEPTH / 2 - 0.8, ztop - 0.3, rot=90)
    a.put("chimney_cluster", x0 + 6 + 0.1, -DEPTH / 2 + 0.8, ztop - 0.3, rot=-90)
    for s in range(n_st):
        a.put("drainpipe_3", x0 + 5.75, 0.0, s * H)
    a.put("drain_hopper", x0 + 5.75, 0.0, zt - 0.5)
    for s in (2, 3, 4):
        a.put("tie_plate_round", x0 + 2.0, 0.0, s * H - 0.25)
        a.put("tie_plate_round", x0 + 4.0, 0.0, s * H - 0.25)


def warehouse(a, x0):
    """Dock warehouse: yellow stock brick, loading-door stack with hoist, corbel cornice, parapet."""
    n_st = 4
    for s in range(n_st):
        z = s * H
        if s == 0:
            a.front(x0, z, ["window_arched_brick_yellow_2x3", "door_cart_brick_yellow_4x3",
                            "window_arched_brick_yellow_2x3"])
        else:
            a.front(x0, z, ["window_arched_brick_yellow_2x3", "door_loading_brick_yellow_2x3",
                            "window_arched_brick_yellow_2x3", "window_arched_brick_yellow_2x3"])
        a.side_left(x0, 0.0, z, ["wall_brick_yellow_2x3"] * 3)
        a.side_right(x0 + 8, 0.0, z, ["window_arched_brick_yellow_2x3"] * 3 if s else
                     ["wall_brick_yellow_2x3"] * 3)
        a.back(x0, -DEPTH, z, ["wall_brick_yellow_2x3"] * 4)
    a.put("hoist_beam", x0 + 2, 0.0, (n_st - 1) * H)
    zt = n_st * H
    for k in range(4):
        a.put("cornice_corbel_2", x0 + k * W, 0.0, zt)
    a.put("cornice_corbel_corner", x0, 0.0, zt)
    a.put("cornice_corbel_corner", x0 + 8, 0.0, zt, rot=-90)
    for k in range(3):
        a.put("cornice_corbel_2", x0 + 8, -k * W, zt, rot=-90)
        a.put("cornice_corbel_2", x0, -(k + 1) * W, zt, rot=90)
    zc = 0.64
    for k in range(4):
        a.put("parapet_brick_red_2", x0 + k * W, 0.0, zt + zc)
    a.roof(x0, 4, zt, y_front=-0.5)
    a.put("gable_plain_brick_yellow", x0, -DEPTH - 0.5, zt, rot=90)
    a.put("gable_plain_brick_yellow", x0 + 8, -0.5, zt, rot=-90)
    a.put("chimney_cluster", x0 + 5.2, -DEPTH / 2 - 0.5 + 0.36, zt + RISE - 0.9)
    for s in range(n_st):
        a.put("drainpipe_3", x0 + 0.15, 0.0, s * H)
        a.put("tie_plate_cross", x0 + 6.0, 0.0, s * H + 2.85)
    a.put("drain_hopper", x0 + 0.15, 0.0, zt - 0.5)
    # side: iron catwalk and pipe along the left wall
    for k in range(3):
        a.put("catwalk_iron_2", x0, -(k + 1) * W, H, rot=90)
        a.put("pipe_iron_2", x0, -(k + 1) * W, 2.2, rot=90)


def mansion(a, x0):
    """Corner terrace house: stucco rusticated ground floor, red brick above, balconies, classic cornice."""
    n_st = 4
    a.front(x0, 0.0, ["window_sash_stucco_2x3", "door_townhouse_stucco_2x3", "window_sash_stucco_2x3"])
    a.side_right(x0 + 6, 0.0, 0.0, ["window_sash_stucco_2x3", "wall_rusticated_stucco_2x3",
                                    "window_sash_stucco_2x3"])
    a.side_left(x0, 0.0, 0.0, ["wall_rusticated_stucco_2x3"] * 3)
    lit = {(1, 0), (2, 2), (1, 2), (3, 1)}
    for s in range(1, n_st):
        z = s * H
        row = ["window_sash_brick_red_lit_2x3" if (s, k) in lit else "window_sash_brick_red_2x3" for k in range(3)]
        a.front(x0, z, row)
        a.side_right(x0 + 6, 0.0, z, ["window_sash_brick_red_2x3", "wall_brick_red_2x3",
                                      "window_sash_brick_red_lit_2x3" if s == 2 else "window_sash_brick_red_2x3"])
        a.side_left(x0, 0.0, z, ["wall_brick_red_2x3"] * 3)
        a.put("corner_quoins_outer_3", x0 + 6, 0.0, z, rot=-90)
        a.put("corner_quoins_outer_3", x0, 0.0, z)
    for s in range(n_st):
        a.back(x0, -DEPTH, s * H, ["wall_brick_red_2x3"] * 3)
    a.put("corner_pilaster_outer_3", x0 + 6, 0.0, 0.0, rot=-90)
    a.put("corner_pilaster_outer_3", x0, 0.0, 0.0)
    for k in range(3):
        a.put("balcony_iron_2", x0 + k * W, 0.0, H)
        a.put("plinth_2", x0 + k * W, 0.0, 0.0)
        a.put("plinth_2", x0 + 6, -k * W, 0.0, rot=-90)
        a.put("string_course_2", x0 + k * W, 0.0, H)
        a.put("string_course_2", x0 + 6, -k * W, H, rot=-90)
    a.put("plinth_corner", x0 + 6, 0.0, 0.0, rot=-90)
    a.put("string_course_corner", x0 + 6, 0.0, H, rot=-90)
    a.put("string_course_corner", x0, 0.0, H)
    zt = n_st * H
    for k in range(3):
        a.put("cornice_classic_2", x0 + k * W, 0.0, zt)
        a.put("cornice_classic_2", x0 + 6, -k * W, zt, rot=-90)
        a.put("parapet_brick_red_2", x0 + k * W, 0.0, zt + 0.78)
        a.put("parapet_brick_red_2", x0 + 6, -k * W, zt + 0.78, rot=-90)
    a.put("cornice_classic_corner", x0 + 6, 0.0, zt, rot=-90)
    a.put("cornice_classic_corner", x0, 0.0, zt)
    a.roof(x0, 3, zt, y_front=-0.5)
    a.put("gable_plain_brick_red", x0, -DEPTH - 0.5, zt, rot=90)
    a.put("gable_plain_brick_red", x0 + 6, -0.5, zt, rot=-90)
    a.put("chimney_cluster", x0 - 0.15, -DEPTH / 2 - 0.5 - 0.8, zt + RISE - 0.4, rot=90)
    a.put("chimney_cluster", x0 + 6 + 0.15, -DEPTH / 2 - 0.5 + 0.8, zt + RISE - 0.4, rot=-90)
    for s in range(n_st):
        a.put("drainpipe_3", x0 + 6, -5.75, s * H, rot=-90)
    a.put("drain_hopper", x0 + 6, -5.75, zt - 0.5, rot=-90)
    a.put("tie_plate_round", x0 + 6, -3.0, 2 * H - 0.25, rot=-90)


def catalog(a, x0, y0):
    """Every module once, on a line per family, for a kit overview shot."""
    rows = {}
    for o in bpy.data.collections["Kit"].objects:
        fam = None
        n = o.name[3:]
        for key, f in (("wall", "wall"), ("plinth", "wall"), ("window", "window"), ("door", "door"),
                       ("hoist", "door"), ("corner", "corner"), ("column", "corner"), ("beam", "corner"),
                       ("string", "trim"), ("cornice", "trim"), ("parapet", "trim"), ("roof", "roof"),
                       ("gable", "roof"), ("chimney", "roof")):
            if n.startswith(key):
                fam = f
                break
        rows.setdefault(fam or "detail", []).append(o)
    order = ["detail", "trim", "corner", "door", "window", "wall", "roof"]
    z = 0.5
    width = 0.0
    for fam in order:
        x = x0
        row_h = 0.0
        for o in sorted(rows.get(fam, []), key=lambda ob: ob.name):
            bb = [Vector(c) for c in o.bound_box]
            mn = Vector((min(c.x for c in bb), min(c.y for c in bb), min(c.z for c in bb)))
            mx = Vector((max(c.x for c in bb), max(c.y for c in bb), max(c.z for c in bb)))
            a.put(o.name[3:], x - mn.x, y0, z - mn.z)
            x += (mx.x - mn.x) + 0.8
            row_h = max(row_h, mx.z - mn.z)
        width = max(width, x - x0)
        z += row_h + 1.0
    return width, z


# ------------------------------------------------------------------ scene
def setup_world(engine):
    sc = bpy.context.scene
    pv = P["preview"]
    world = bpy.data.worlds.new("NightSky")
    sc.world = world
    world.use_nodes = True
    nt = world.node_tree
    nt.nodes.clear()
    env = nt.nodes.new("ShaderNodeTexEnvironment")
    env.image = bpy.data.images.load(os.path.join(ROOT, pv["hdri"]))
    bg = nt.nodes.new("ShaderNodeBackground")
    bg.inputs["Strength"].default_value = pv["hdri_strength"]
    out = nt.nodes.new("ShaderNodeOutputWorld")
    nt.links.new(env.outputs["Color"], bg.inputs["Color"])
    nt.links.new(bg.outputs["Background"], out.inputs["Surface"])

    moon = bpy.data.lights.new("Moon", "SUN")
    moon.energy = pv["moon_strength"]
    moon.color = pv["moon_color"]
    moon.angle = math.radians(1.5)
    mo = bpy.data.objects.new("Moon", moon)
    mo.rotation_euler = [math.radians(a) for a in pv["moon_angle_deg"]]
    sc.collection.objects.link(mo)

    sc.render.engine = "BLENDER_EEVEE" if engine == "EEVEE" else "CYCLES"
    if engine == "EEVEE":
        sc.eevee.taa_render_samples = pv["eevee_samples"]
    else:
        sc.cycles.samples = pv["cycles_samples"]
        sc.cycles.use_denoising = True
        # 0 — все ядра (предела потоков на этом ПК нет), иначе — ровно столько.
        if pv["cycles_threads"] > 0:
            sc.render.threads_mode = "FIXED"
            sc.render.threads = pv["cycles_threads"]
        else:
            sc.render.threads_mode = "AUTO"
    sc.render.resolution_x, sc.render.resolution_y = pv["resolution"]
    sc.render.image_settings.file_format = "PNG"
    sc.render.resolution_percentage = int(SCALE[0])
    sc.view_settings.view_transform = "AgX"
    sc.view_settings.look = "AgX - Medium High Contrast"
    sc.view_settings.exposure = pv["exposure"]


def ground():
    pv = P["preview"]
    tid = pv["ground_texture"]
    d = os.path.join(ROOT, "game", "assets", "third_party", "polyhaven", "textures", tid)
    mat = bpy.data.materials.new("Preview_Cobbles")
    mat.use_nodes = True
    nt = mat.node_tree
    bsdf = nt.nodes["Principled BSDF"]
    tc = nt.nodes.new("ShaderNodeTexCoord")
    mp = nt.nodes.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = (0.5, 0.5, 0.5)
    nt.links.new(tc.outputs["Object"], mp.inputs["Vector"])
    files = {c: [f for f in os.listdir(d) if ("_%s_" % c) in f and f.endswith(".jpg")][0] for c in ("diff", "nor_gl", "arm")}
    td = nt.nodes.new("ShaderNodeTexImage")
    td.image = bpy.data.images.load(os.path.join(d, files["diff"]))
    nt.links.new(mp.outputs["Vector"], td.inputs["Vector"])
    nt.links.new(td.outputs["Color"], bsdf.inputs["Base Color"])
    tn = nt.nodes.new("ShaderNodeTexImage")
    tn.image = bpy.data.images.load(os.path.join(d, files["nor_gl"]))
    tn.image.colorspace_settings.name = "Non-Color"
    nt.links.new(mp.outputs["Vector"], tn.inputs["Vector"])
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nt.links.new(tn.outputs["Color"], nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], bsdf.inputs["Normal"])
    bsdf.inputs["Roughness"].default_value = 0.35
    me = bpy.data.meshes.new("Ground")
    s = 120.0
    me.from_pydata([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], [], [(0, 1, 2, 3)])
    me.materials.append(mat)
    ob = bpy.data.objects.new("Ground", me)
    ob.location = (20.0, 0.0, -0.002)
    bpy.context.scene.collection.objects.link(ob)


def lamp(coll, x, y, z):
    pv = P["preview"]
    li = bpy.data.lights.new("Lamp", "POINT")
    li.energy = pv["lamp_power_w"]
    li.color = pv["lamp_color"]
    li.shadow_soft_size = 0.08
    o = bpy.data.objects.new("Lamp", li)
    o.location = (x, y, z)
    coll.objects.link(o)


def camera(name, loc, target, lens=26.0):
    cam = bpy.data.cameras.new(name)
    cam.lens = lens
    cam.clip_end = 400.0
    o = bpy.data.objects.new(name, cam)
    o.location = loc
    d = Vector(target) - Vector(loc)
    o.rotation_euler = d.to_track_quat("-Z", "Y").to_euler()
    bpy.context.scene.collection.objects.link(o)
    return o


SCALE = ["100"]


def main():
    o = args()
    SCALE[0] = o["scale"]
    os.makedirs(o["out"], exist_ok=True)
    kit = bpy.data.collections["Kit"]
    for m in bpy.data.materials:
        if m.name.startswith("KO_"):
            m.use_backface_culling = True  # mimic Godot: flipped faces would show as holes
    setup_world(o["engine"])
    ground()
    town = Assembler("Town")
    tenement(town, 0.0)
    warehouse(town, 11.0)
    mansion(town, 24.0)
    lamps = bpy.data.collections.new("Lamps")
    bpy.context.scene.collection.children.link(lamps)
    for (x, y) in ((-1.5, 3.0), (4.0, 3.0), (9.5, 3.5), (16.0, 3.0), (22.0, 3.0), (31.5, 2.5), (32.0, -4.0)):
        lamp(lamps, x, y, 3.4)
    for (x, y, z) in ((3.0, -0.6, 1.4), (14.0, 1.2, 1.6), (27.0, -0.6, 1.4)):
        lamp(lamps, x, y + 0.9, z + 1.2)
    cat = Assembler("Catalog")
    cw, ch = catalog(cat, 100.0, 60.0)
    cat_cam = camera("Cam_Catalog", (100.0 + cw / 2 + 16.0, 60.0 + 80.0, ch / 2 + 8.0), (100.0 + cw / 2, 60.0, ch / 2), 50.0)
    cat_cam.data.type = "ORTHO"
    cat_cam.data.ortho_scale = max(cw, ch * 16.0 / 9.0) * 1.06
    kit.hide_render = True
    for ob in kit.objects:
        ob.hide_render = True
    shots = {
        "tenement": (camera("Cam_Tenement", (12.0, 17.5, 1.7), (2.5, -2.0, 9.5), 24.0), ["Town", "Lamps"]),
        "warehouse": (camera("Cam_Warehouse", (24.0, 13.0, 1.6), (15.0, -2.0, 7.0), 24.0), ["Town", "Lamps"]),
        "mansion_corner": (camera("Cam_Mansion", (39.0, 12.0, 1.7), (29.5, -2.5, 7.5), 24.0), ["Town", "Lamps"]),
        "street": (camera("Cam_Street", (40.0, 26.0, 5.0), (12.0, -3.0, 8.0), 26.0), ["Town", "Lamps"]),
        "closeup": (camera("Cam_Closeup", (33.2, 5.2, 1.5), (29.2, -0.5, 4.2), 22.0), ["Town", "Lamps"]),
        "catalog": (cat_cam, ["Catalog"]),
    }
    sc = bpy.context.scene
    for name, (cam, colls) in shots.items():
        if o["shots"] and name not in o["shots"]:
            continue
        for c in ("Town", "Lamps", "Catalog"):
            bpy.data.collections[c].hide_render = c not in colls
        if name == "catalog":
            sc.world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
            bpy.data.objects["Moon"].data.energy = 2.5
            bpy.data.objects["Ground"].hide_render = True
        sc.camera = cam
        sc.render.filepath = os.path.join(o["out"], name + ".png")
        bpy.ops.render.render(write_still=True)
        print("[preview] wrote", sc.render.filepath)


if __name__ == "__main__":
    main()
