"""Build the original facade kit: textures -> materials -> modules -> GLB + manifest + .blend.

Run (from anywhere):
    blender --background --factory-startup --python tools/blender/facade_kit/build_kit.py
Optional args after "--":  --params <json>  --out <glb path>  --no-textures (reuse _build/textures)

Everything dimensional lives in kit_params.json. This file only lists which modules exist and
which material variant each one uses.
"""
import json
import os
import sys
import time

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from kit_lib import geo, materials, textures  # noqa: E402
from kit_lib import mod_details as D  # noqa: E402
from kit_lib import mod_trims as R  # noqa: E402
from kit_lib import mod_walls as Wl  # noqa: E402

ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
BUILD = os.path.join(HERE, "_build")
KIT_DIR = os.path.join(ROOT, "game", "assets", "kit_original")

# (name, family, builder, kwargs) -- names are the node / mesh names in the GLB
REGISTRY = [
    # walls
    ("wall_brick_red_2x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Brick_Red")),
    ("wall_brick_yellow_2x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Brick_Yellow")),
    ("wall_brick_dark_2x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Brick_Dark")),
    ("wall_rubble_2x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Rubble")),
    ("wall_harl_2x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Harl")),
    ("wall_brick_red_1x3", "wall", Wl.wall_plain, dict(wall_mat="KO_Brick_Red", width=1.0)),
    ("wall_rusticated_stucco_2x3", "wall", Wl.wall_rusticated, dict(wall_mat="KO_Stucco")),
    ("plinth_2", "wall", Wl.plinth, {}),
    ("plinth_corner", "wall", R.plinth_corner, {}),
    # openings
    ("window_sash_brick_red_2x3", "window", Wl.window_sash, dict(wall_mat="KO_Brick_Red", glass_mat="KO_Glass")),
    ("window_sash_brick_red_lit_2x3", "window", Wl.window_sash,
     dict(wall_mat="KO_Brick_Red", glass_mat="KO_Glass_Lit")),
    ("window_sash_stucco_2x3", "window", Wl.window_sash, dict(wall_mat="KO_Stucco", glass_mat="KO_Glass")),
    ("window_tenement_harl_2x3", "window", Wl.window_tenement, dict(wall_mat="KO_Harl", glass_mat="KO_Glass")),
    ("window_arched_brick_yellow_2x3", "window", Wl.window_arched,
     dict(wall_mat="KO_Brick_Yellow", glass_mat="KO_Glass", ring_mat="KO_Brick_Red")),
    ("door_townhouse_stucco_2x3", "door", Wl.door_townhouse, dict(wall_mat="KO_Stucco", fanlight_mat="KO_Glass_Lit")),
    ("door_loading_brick_yellow_2x3", "door", Wl.door_loading, dict(wall_mat="KO_Brick_Yellow")),
    ("door_cart_brick_yellow_4x3", "door", Wl.door_cart, dict(wall_mat="KO_Brick_Yellow")),
    ("hoist_beam", "door", D.hoist_beam, {}),
    # corners and columns
    ("corner_quoins_outer_3", "corner", R.corner_quoins, {}),
    ("corner_pilaster_outer_3", "corner", R.corner_pilaster, {}),
    ("corner_quoins_inner_3", "corner", R.corner_inner, {}),
    ("column_cast_iron_3", "corner", R.column_iron, {}),
    ("beam_iron_2", "corner", R.beam_iron, {}),
    # horizontal trims
    ("string_course_2", "trim", R.string_course, {}),
    ("string_course_corner", "trim", R.string_course_corner, {}),
    ("cornice_classic_2", "trim", R.cornice_classic, {}),
    ("cornice_classic_corner", "trim", R.cornice_classic_corner, {}),
    ("cornice_corbel_2", "trim", R.cornice_corbel, dict(brick_mat="KO_Brick_Dark")),
    ("cornice_corbel_corner", "trim", R.cornice_corbel_corner, dict(brick_mat="KO_Brick_Dark")),
    ("parapet_brick_red_2", "trim", R.parapet, dict(brick_mat="KO_Brick_Red")),
    # roof
    ("roof_slate_2", "roof", R.roof_slope, {}),
    ("gable_plain_brick_yellow", "roof", R.gable_plain, dict(wall_mat="KO_Brick_Yellow")),
    ("gable_plain_brick_red", "roof", R.gable_plain, dict(wall_mat="KO_Brick_Red")),
    ("gable_crowstep_rubble", "roof", R.gable_crowstep, dict(wall_mat="KO_Rubble")),
    ("chimney_cluster", "roof", R.chimney_cluster, dict(brick_mat="KO_Brick_Dark")),
    # attachments
    ("oriel_2x3", "detail", D.oriel, dict(body_mat="KO_Stucco", glass_mat="KO_Glass")),
    ("jetty_harl_2x3", "detail", D.jetty, dict(wall_mat="KO_Harl")),
    ("balcony_iron_2", "detail", D.balcony, {}),
    ("drainpipe_3", "detail", D.drainpipe, {}),
    ("drain_hopper", "detail", D.hopper, {}),
    ("tie_plate_round", "detail", D.tie_plate_round, {}),
    ("tie_plate_cross", "detail", D.tie_plate_cross, {}),
    ("catwalk_iron_2", "detail", D.catwalk, {}),
    ("pipe_iron_2", "detail", D.pipe, {}),
]

PREFIX = "KO_"


def parse_args():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    opts = {"params": os.path.join(HERE, "kit_params.json"), "out": os.path.join(KIT_DIR, "kit_original.glb"),
            "textures": True}
    i = 0
    while i < len(argv):
        if argv[i] == "--params":
            opts["params"] = argv[i + 1]
            i += 2
        elif argv[i] == "--out":
            opts["out"] = argv[i + 1]
            i += 2
        elif argv[i] == "--no-textures":
            opts["textures"] = False
            i += 1
        else:
            raise SystemExit("unknown argument: %s" % argv[i])
    return opts


def reset_scene():
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)


def prepare_textures(P, rebuild):
    tex_dir = os.path.join(BUILD, "textures")
    os.makedirs(tex_dir, exist_ok=True)
    if rebuild:
        for f in os.listdir(tex_dir):
            if f.endswith(".jpg"):
                os.remove(os.path.join(tex_dir, f))
        tiling = textures.build_tiling(ROOT, P, tex_dir)
        trim = textures.build_trim_sheet(ROOT, P, tex_dir, os.path.join(HERE, "trim_override"))
    else:
        names = [k for k in P["tiling_materials"] if not k.startswith("_")] + [P["trim_sheet"]["material"]]
        tiling = {n: {c: os.path.join(tex_dir, "%s_%s.jpg" % (n, c)) for c in textures.CHANNELS} for n in names}
        trim = {}
    tiling.update(trim)
    return tiling


def tri_count(obj):
    dg = bpy.context.evaluated_depsgraph_get()
    ev = obj.evaluated_get(dg)
    m = ev.to_mesh()
    m.calc_loop_triangles()
    n = len(m.loop_triangles)
    ev.to_mesh_clear()
    return n


def build_module(name, fn, kwargs, ctx, P, mats, coll):
    mb = geo.MeshBuilder(name, ctx)
    info = fn(mb, P, **kwargs)
    geo.jitter(mb.bm, P, info["seams"], info.get("jitter", 1.0))
    geo.finalize_shading(mb.bm, P)
    mesh = bpy.data.meshes.new(PREFIX + name)
    mb.bm.normal_update()
    mb.bm.to_mesh(mesh)
    mb.bm.free()
    for mname in mb.mat_names:
        mesh.materials.append(mats[mname])
    obj = bpy.data.objects.new(PREFIX + name, mesh)
    coll.objects.link(obj)
    mod = obj.modifiers.new("WeightedNormal", "WEIGHTED_NORMAL")
    mod.mode = "FACE_AREA"
    mod.weight = P["shading"]["weighted_normal_weight"]
    mod.keep_sharp = True
    obj["ko_size_m"] = info["size"]
    obj["ko_anchor"] = info["anchor"]
    obj["ko_materials"] = list(mb.mat_names)
    return obj, info


def export_glb(objs, path):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    bpy.ops.object.select_all(action="DESELECT")
    for o in objs:
        o.select_set(True)
    bpy.context.view_layer.objects.active = objs[0]
    bpy.ops.export_scene.gltf(
        filepath=path, export_format="GLB", use_selection=True, export_apply=True, export_yup=True,
        export_texcoords=True, export_normals=True, export_tangents=False, export_materials="EXPORT",
        export_image_format="AUTO", export_cameras=False, export_lights=False, export_extras=True,
        export_animations=False, export_copyright="Original work of the project (see README.md)")


def main():
    t0 = time.time()
    opts = parse_args()
    with open(opts["params"], encoding="utf-8") as fh:
        P = json.load(fh)
    reset_scene()
    tex_paths = prepare_textures(P, opts["textures"])
    mats = materials.build_all(P, tex_paths)
    ctx = geo.KitContext(P)
    coll = bpy.data.collections.new("Kit")
    bpy.context.scene.collection.children.link(coll)
    objs, manifest = [], []
    for name, family, fn, kwargs in REGISTRY:
        obj, info = build_module(name, fn, kwargs, ctx, P, mats, coll)
        objs.append(obj)
        tris = tri_count(obj)
        obj["ko_tris"] = tris
        manifest.append({"name": PREFIX + name, "family": family, "tris": tris, "size_m": info["size"],
                         "anchor": info["anchor"], "materials": list(obj["ko_materials"])})
        print("[kit] %-36s %6d tris  %s" % (PREFIX + name, tris, ",".join(obj["ko_materials"])))
    export_glb(objs, opts["out"])
    man_path = os.path.join(os.path.dirname(opts["out"]), "kit_manifest.json")
    with open(man_path, "w", encoding="utf-8") as fh:
        json.dump({"generator": "tools/blender/facade_kit/build_kit.py", "grid": P["grid"],
                   "texel_px_per_m": P["texel"]["px_per_m"], "modules": manifest}, fh, indent=2)
    os.makedirs(BUILD, exist_ok=True)
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(BUILD, "kit.blend"))
    print("[kit] %d modules, %d tris total, exported %s in %.1f s" %
          (len(objs), sum(m["tris"] for m in manifest), opts["out"], time.time() - t0))


if __name__ == "__main__":
    main()
