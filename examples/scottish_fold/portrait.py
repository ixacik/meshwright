"""Blender background script. Use -- study, -- portrait or -- full after -P portrait.py."""

import itertools
import sys
from pathlib import Path

import bmesh
import bpy
import numpy as np
from mathutils import Vector

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here))

from coat import cs, gauss, local, path, pigment, radius, region, sat, sn

out = here.parents[1] / "out" / "ScottishFold"
mode = sys.argv[-1]
final = mode == "full"
rng = np.random.default_rng(1408)
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
bpy.ops.import_scene.gltf(filepath=str(out / "model.glb"))
# GLB splits vertices at UV seams. Restore the authored continuous cage.
skin = bpy.data.objects["skin"].data
bm = bmesh.new()
bm.from_mesh(skin)
bmesh.ops.remove_doubles(bm, verts=list(bm.verts), dist=1e-8)
assert all(e.is_manifold for e in bm.edges)
assert len(bm.verts) - len(bm.edges) + len(bm.faces) == 2
print("Closed skin", len(bm.verts), len(bm.faces), flush=True)
bm.to_mesh(skin)
bm.free()
skin.update()
sc.render.engine = "CYCLES"
sc.cycles.samples = 32 if final else 6
sc.cycles.use_denoising = True
sc.cycles.max_bounces = 5
sc.cycles.diffuse_bounces = 2
sc.cycles.use_adaptive_sampling = True
sc.cycles.adaptive_threshold = 0.026
sc.cycles.sample_clamp_indirect = 3
pref = bpy.context.preferences.addons["cycles"].preferences
for typ in ["METAL", "OPTIX", "CUDA", "HIP"] if final else []:
    try:
        pref.compute_device_type = typ
    except TypeError:
        continue
    pref.refresh_devices()
    if any(d.type == typ for d in pref.devices):
        for d in pref.devices:
            d.use = d.type == typ
        sc.cycles.device = "GPU"
        break


def shader(name, color):
    mat = bpy.data.materials.new(name)
    if bpy.app.version < (5, 0, 0):
        mat.use_nodes = True
    node = mat.node_tree.nodes.get("Principled BSDF")
    node.inputs["Base Color"].default_value = (*color, 1)
    return mat, node


hair, bsdf = shader("Silver • guard hairs", (0.2, 0.2, 0.2))
bsdf.inputs["Roughness"].default_value = 0.59
bsdf.inputs["Specular IOR Level"].default_value = 0.26
bsdf.inputs["Sheen Weight"].default_value = 0.16
att = hair.node_tree.nodes.new("ShaderNodeAttribute")
att.attribute_name = "ticking"
att.location = (-360, 350)
hair.node_tree.links.new(att.outputs["Color"], bsdf.inputs["Base Color"])


def unit(p):
    return p / np.maximum(np.linalg.norm(p, axis=-1, keepdims=True), 1e-8)


def coords(v):
    return v[:, [0, 2, 1]] * [1, -1, 1] * 0.001


def sample(obj, count):
    mesh = obj.data
    n = len(mesh.vertices)
    v = np.empty(n * 3, np.float32)
    mesh.vertices.foreach_get("co", v)
    v = v.reshape(-1, 3)[:, [0, 2, 1]] * [1000, 1000, -1000]
    normals = np.empty(n * 3, np.float32)
    mesh.vertices.foreach_get("normal", normals)
    normals = normals.reshape(-1, 3)[:, [0, 2, 1]] * [1, 1, -1]
    inds = np.empty(len(mesh.loop_triangles) * 3, np.int32)
    mesh.loop_triangles.foreach_get("vertices", inds)
    inds = inds.reshape(-1, 3)
    a, b, c = v[inds].transpose(1, 0, 2)
    area = np.linalg.norm(np.cross(b - a, c - a), axis=1)
    tr = inds[rng.choice(len(inds), size=count, p=area / area.sum())]
    w = rng.exponential(size=(count, 3, 1))
    w /= w.sum(axis=1, keepdims=True)
    return (v[tr] * w).sum(axis=1), unit((normals[tr] * w).sum(axis=1))


def comb(p, n, kind):
    x, y, z = p.T
    a = abs(x)
    s = np.sign(x)
    one = np.ones_like(a)
    if kind == "mask":
        front = sat((z - 6) / 35)
        r = radius(a, y)
        cheek = sat((-y + 9) / 24)
        up = np.tanh((y + 6) / 9)
        flow = np.column_stack(
            [
                np.tanh(x / 15) * (0.79 + 0.23 * cheek),
                up * 0.79 - 0.5 * cheek - 0.83 * (1 - front),
                -0.75 - 0.54 * (1 - front),
            ]
        )
        l = 9.7 - 5.3 * front + 1.9 * gauss((y + 22) / 14)
        l *= 1 - 0.8 * gauss((r - 11) / 4) * front
        l *= 1 - 0.75 * gauss(a / 24) * sat((z - 52) / 13)
        l *= 1 - 0.54 * gauss(a / 22) * gauss((y + 42) / 9) * front
        l *= 1 - front * (1 - sat((r - 10.75) / 1.8))
        l *= 1 - sat((z - 69) / 5) * gauss(a / 11) * gauss((y + 22) / 7)
        l *= 1 - 0.45 * gauss((y - 28) / 21) * front
        ear = sat((0.5 * (a - 46) + 0.866 * (y - 40) + 6) / 9) * sat(
            (28 - abs(0.866 * (a - 46) - 0.5 * (y - 40))) / 8
        )
        l = l * (1 - ear) + 3.6 * ear
        flow = (
            flow * (1 - ear[:, None])
            + np.column_stack([0.34 * s, -0.6 * one, 0.85 * one]) * ear[:, None]
        )
        loft = 0.53
    elif kind == "mantle":
        leg = sat((z - 23) / 38) * sat((182 - y) / 76)
        flow = np.column_stack(
            [
                0.38 * np.tanh(x / 42),
                -0.93 * one,
                -0.87
                + 0.84 * sat((z + 15) / 72)
                + 0.57 * leg
                + 0.43 * sat((64 - y) / 39),
            ]
        )
        l = 12 + 1.6 * gauss((y - 203) / 44) + 3 * gauss((y - 110) / 50)
        l *= 1 - 0.49 * leg - 0.31 * sat((43 - y) / 28)
        loft = 0.68
    elif kind == "plume":
        dist = one * 1e7
        flow = p.copy()
        for start, end in itertools.pairwise(path):
            d = end[:3] - start[:3]
            v = p - start[:3]
            q = np.linalg.norm(
                v - sat((v * d).sum(axis=1) / np.dot(d, d))[:, None] * d, axis=1
            )
            flow[q < dist] = d
            dist = np.minimum(q, dist)
        l = 13 * one
        loft = 0.72

    if kind in ("mantle", "plume"):
        l *= sat((y - 1) / 5)
    flow = unit(flow)
    tang = unit(flow - n * (n * flow).sum(axis=1, keepdims=True))
    # Small locks follow one another. Random deviations separate the tips.
    swirl = np.column_stack(
        [
            np.sin(0.45 * y + 0.27 * z),
            np.cos(0.33 * x - 0.53 * z),
            np.sin(0.51 * x + 0.45 * y),
        ]
    )
    tang = unit(tang + 0.16 * swirl + rng.normal(0, 0.134, p.shape))
    guard = rng.random(len(p)) < 0.052
    l *= np.clip(
        rng.normal(1, 0.17, len(p))
        + 0.48 * guard
        + 0.07 * np.cos(0.42 * x + 0.21 * y - 0.35 * z),
        0.38,
        1.9,
    )
    elev = loft * rng.uniform(0.64, 1.42, len(p))
    scale = np.clip(rng.lognormal(0.01, 0.155, len(p)), 0.6, 1.6) + 0.11 * guard
    return l, elev, tang, scale


def groom(name, count):
    obj = bpy.data.objects[name]
    p, n = sample(obj, count)
    h, t = region(p)
    # Share a continuous pigment field and feather adjacent comb directions.
    pick = rng.random(count)
    l = np.empty(count)
    e = np.empty(count)
    tang = np.empty_like(p)
    rgb = pigment(p, "skin")
    rot = np.array([[cs, 0, sn], [0, 1, 0], [-sn, 0, cs]])
    for kind, idx in [
        ("mask", pick < h),
        ("plume", pick < t),
        ("mantle", pick >= np.maximum(h, t)),
    ]:
        pt, normal = p[idx], n[idx]
        if kind == "mask":
            pt, normal = local(pt), normal @ rot
        lengths, elev, direction, scale = comb(pt, normal, kind)
        l[idx], e[idx] = lengths, elev
        tang[idx] = direction @ rot.T if kind == "mask" else direction
        rgb[idx] *= scale[:, None]
    # Keep the short chin coat separate from the longer hair of the chest.
    x, y, z = local(p).T
    chin = gauss(x / 23) * gauss((y + 50) / 11) * sat((z - 24) / 19)
    l *= 1 - 0.7 * chin
    rgb *= (1 - 0.18 * chin)[:, None]
    valid = l > 0.38
    p, n, l, e, tang, rgb = [v[valid] for v in (p, n, l, e, tang, rgb)]
    count = len(p)
    data = bpy.data.hair_curves.new(name + " • fibres")
    data.add_curves([4] * count)
    roots = bpy.data.objects.new("Groom • " + name, data)
    sc.collection.objects.link(roots)
    roots.matrix_world = obj.matrix_world
    data.materials.append(hair)
    strand = np.empty((count, 4, 3), np.float32)
    kink = rng.normal(0, 0.034, p.shape)
    for i, t in enumerate([0, 0.31, 0.68, 1]):
        pt = p + l[:, None] * (
            n * (e * (1.28 * t - 0.56 * t * t) - 0.048)[:, None]
            + tang * (0.53 * t + 0.39 * t * t)
            + kink * np.sin(t * np.pi)
        )
        pt[:, 1] = pt[:, 1].clip(0.075)
        strand[:, i] = coords(pt)
    data.attributes["position"].data.foreach_set("vector", strand.ravel())
    width = (
        (0.068 - 0.016 * h[valid, None]) * rng.uniform(0.64, 1.24, (count, 1)) * 0.001
    )
    radii = (width * [0.74, 1, 0.71, 0.055]).astype("f")
    data.attributes.new("radius", "FLOAT", "POINT").data.foreach_set(
        "value", radii.ravel()
    )
    colors = np.empty((count, 4), np.float32)
    colors[:, :3] = np.power(np.clip(rgb / 255, 0.004, 1), 2.2)
    colors[:, 3] = 1
    data.attributes.new("ticking", "FLOAT_COLOR", "CURVE").data.foreach_set(
        "color", colors.ravel()
    )
    print("Groomed", name, count, flush=True)


groom("skin", 2050000 if final else 740000)


def look(obj, target):
    obj.rotation_euler = (
        (Vector(target) - obj.location).to_track_quat("-Z", "Y").to_euler()
    )


def area(name, pos, energy, width, height, color, aim=(0, 0, 0.24)):
    data = bpy.data.lights.new(name, "AREA")
    light = bpy.data.objects.new(name, data)
    sc.collection.objects.link(light)
    data.energy = energy
    data.color = color
    data.shape = "RECTANGLE"
    data.size = width
    data.size_y = height
    light.location = pos
    look(light, aim)
    return light


sc.world = bpy.data.worlds.new("Skylight")
sc.world.color = (0.12, 0.14, 0.18)
area("Window", (-0.41, -0.49, 0.71), 9, 0.29, 0.41, (1, 0.89, 0.76))
area("Bounce", (0.55, -0.34, 0.42), 3.5, 0.51, 0.56, (0.82, 0.9, 1))
area("Sunlit edge", (0.19, 0.35, 0.59), 13, 0.26, 0.44, (1, 0.82, 0.59))
area("Lintel", (-0.08, -0.66, 0.47), 0.68, 0.21, 0.03, (1, 0.96, 0.91))
bpy.ops.mesh.primitive_plane_add(
    size=10, location=(0, 1.48, 2), rotation=(np.pi / 2, 0, 0)
)
wall = bpy.context.object
wall.name = "Backdrop"
wall.data.materials.append(shader("Walnut", (0.072, 0.048, 0.035))[0])
bpy.ops.mesh.primitive_plane_add(size=70)
ground = bpy.context.object
ground.name = "Warm slate"
mat, floor = shader("Warm slate", (0.115, 0.087, 0.07))
floor.inputs["Roughness"].default_value = 0.87
ground.data.materials.append(mat)
ground.location.z = -0.00015
sc.view_settings.view_transform = "AgX"
sc.view_settings.look = "AgX - Medium High Contrast"
sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = "PNG"
sc.render.image_settings.color_mode = "RGB"


def camera(name, pos, target, lens):
    bpy.ops.object.camera_add(location=pos)
    cam = bpy.context.object
    cam.name = name
    cam.data.lens = lens
    cam.data.clip_start = 0.01
    look(cam, target)
    cam.data.dof.use_dof = True
    cam.data.dof.focus_distance = (cam.location - Vector((0.014, -0.145, 0.305))).length
    cam.data.dof.aperture_fstop = 22
    return cam


pose = camera("Seated", (0.42, -1.13, 0.37), (0.024, -0.014, 0.173), 92)
close = camera("Portrait", (0.132, -0.747, 0.33), (0.008, -0.103, 0.29), 100)


def shoot(cam, file, w, h):
    sc.camera = cam
    sc.render.resolution_x = w
    sc.render.resolution_y = h
    sc.render.filepath = str(out / file)
    bpy.ops.render.render(write_still=True)


if final:
    rear = camera("Tail", (0.48, 1.14, 0.48), (0.024, 0.012, 0.17), 90)
    rear.data.dof.focus_distance = (
        rear.location - Vector((0.025, 0.148, 0.115))
    ).length
    sc.camera = pose
    sc.render.resolution_x = 1440
    sc.render.resolution_y = 1600
    sc.render.filepath = "//seated.png"
    bpy.ops.object.select_all(action="DESELECT")
    bpy.context.view_layer.objects.active = bpy.data.objects["skin"]
    bpy.data.objects["skin"].select_set(True)
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                view = area.spaces.active
                view.region_3d.view_distance = 0.57
                view.region_3d.view_location = (0, 0, 0.18)
                view.region_3d.view_rotation = pose.rotation_euler.to_quaternion()
                view.overlay.show_overlays = False
                view.clip_start = 0.001
    bpy.ops.file.pack_all()
    bpy.ops.wm.save_as_mainfile(filepath=str(out / "ScottishFold.blend"), compress=True)
    shoot(pose, "seated.png", 1440, 1600)
    shoot(close, "portrait.png", 1600, 1344)
    shoot(rear, "tail.png", 1152, 1280)
elif mode == "portrait":
    shoot(close, "detail.png", 896, 768)
else:
    shoot(pose, "study.png", 768, 864)
    shoot(close, "detail.png", 896, 768)
