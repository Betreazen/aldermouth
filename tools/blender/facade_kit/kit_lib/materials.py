"""Principled BSDF materials wired so the glTF exporter writes baseColor, normal and ORM.

ARM images (AO, Roughness, Metal) map 1:1 onto glTF ORM: R -> occlusion (through the
"glTF Material Output" group the exporter recognises), G -> roughness, B -> metallic.
"""
import bpy

GLTF_GROUP = "glTF Material Output"


def _gltf_output_group():
    ng = bpy.data.node_groups.get(GLTF_GROUP)
    if ng is None:
        ng = bpy.data.node_groups.new(GLTF_GROUP, "ShaderNodeTree")
        ng.interface.new_socket(name="Occlusion", in_out="INPUT", socket_type="NodeSocketFloat")
    return ng


def _new_material(name):
    mat = bpy.data.materials.get(name) or bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree
    for n in list(nt.nodes):
        nt.nodes.remove(n)
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    out.location = (400, 0)
    bsdf = nt.nodes.new("ShaderNodeBsdfPrincipled")
    bsdf.location = (100, 0)
    nt.links.new(bsdf.outputs["BSDF"], out.inputs["Surface"])
    return mat, nt, bsdf


def textured_material(name, paths):
    mat, nt, bsdf = _new_material(name)
    img_d = bpy.data.images.load(paths["diff"], check_existing=True)
    img_n = bpy.data.images.load(paths["nor_gl"], check_existing=True)
    img_a = bpy.data.images.load(paths["arm"], check_existing=True)
    img_d.colorspace_settings.name = "sRGB"
    img_n.colorspace_settings.name = "Non-Color"
    img_a.colorspace_settings.name = "Non-Color"

    td = nt.nodes.new("ShaderNodeTexImage")
    td.image = img_d
    td.location = (-500, 300)
    nt.links.new(td.outputs["Color"], bsdf.inputs["Base Color"])

    tn = nt.nodes.new("ShaderNodeTexImage")
    tn.image = img_n
    tn.location = (-500, -300)
    nm = nt.nodes.new("ShaderNodeNormalMap")
    nm.location = (-200, -300)
    nt.links.new(tn.outputs["Color"], nm.inputs["Color"])
    nt.links.new(nm.outputs["Normal"], bsdf.inputs["Normal"])

    ta = nt.nodes.new("ShaderNodeTexImage")
    ta.image = img_a
    ta.location = (-500, 0)
    sep = nt.nodes.new("ShaderNodeSeparateColor")
    sep.location = (-200, 0)
    nt.links.new(ta.outputs["Color"], sep.inputs["Color"])
    nt.links.new(sep.outputs["Green"], bsdf.inputs["Roughness"])
    nt.links.new(sep.outputs["Blue"], bsdf.inputs["Metallic"])

    grp = nt.nodes.new("ShaderNodeGroup")
    grp.node_tree = _gltf_output_group()
    grp.location = (100, -400)
    nt.links.new(sep.outputs["Red"], grp.inputs["Occlusion"])
    return mat


def flat_material(name, spec):
    mat, nt, bsdf = _new_material(name)
    bsdf.inputs["Base Color"].default_value = (*spec["base"], 1.0)
    bsdf.inputs["Roughness"].default_value = spec["roughness"]
    bsdf.inputs["Metallic"].default_value = spec["metallic"]
    if "emission" in spec:
        bsdf.inputs["Emission Color"].default_value = (*spec["emission"], 1.0)
        bsdf.inputs["Emission Strength"].default_value = spec["emission_strength"]
    return mat


def build_all(params, tex_paths):
    mats = {}
    for name, paths in tex_paths.items():
        mats[name] = textured_material(name, paths)
    for name, spec in params["flat_materials"].items():
        if name.startswith("_"):
            continue
        mats[name] = flat_material(name, spec)
    return mats
