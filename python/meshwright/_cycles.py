"""Executed by Blender's bundled Python, never by the source parser."""

from hashlib import sha256
import json
from math import cos, radians, sin, tan
from pathlib import Path
import sys

import bpy
from mathutils import Matrix, Vector


def collection(scene, name, key):
    group = next((c for c in scene.collection.children if c.get("mw_group") == key), None)
    if group is None:
        group = bpy.data.collections.new(name)
        group["mw_group"] = key
        scene.collection.children.link(group)
    return group


def shader(tree, kind):
    node = next((node for node in tree.nodes if node.type == kind), None)
    if node is None:
        raise ValueError(f"Expected {kind} shader in {tree.name}")
    return node


def surface_detail(material, layer):
    """Add micrometre relief on top of imported maps, in local metre coordinates."""
    tree = material.node_tree
    bsdf = shader(tree, "BSDF_PRINCIPLED")
    for field, name in (("coat", "Coat Weight"), ("coat_roughness", "Coat Roughness"),
                        ("coat_ior", "Coat IOR"), ("anisotropy", "Anisotropic"),
                        ("sheen", "Sheen Weight"), ("sheen_roughness", "Sheen Roughness"),
                        ("subsurface", "Subsurface Weight"),
                        ("film_nm", "Thin Film Thickness"), ("film_ior", "Thin Film IOR")):
        if field in layer:
            socket = bsdf.inputs.get(name)
            if socket is None and field == "anisotropy":
                socket = bsdf.inputs.get("Anisotropic IOR Level")
            if socket is None:
                raise ValueError(f"{field} requires Blender support for {name}")
            for link in list(socket.links):
                tree.links.remove(link)
            socket.default_value = layer[field]

    relief = layer.get("relief_um", 0)
    variation = layer.get("roughness_variation", 0)
    if not relief and not variation:
        return

    def node(kind, x, y):
        item = tree.nodes.new("ShaderNode" + kind)
        item.location = bsdf.location.x + x, bsdf.location.y + y
        item.label = "Meshwright surface"
        return item

    link = tree.links.new
    if "grain_origin_mm" in layer:
        # A single world-space field crosses part boundaries. The same point
        # keeps its phase even when the mesh is retessellated or resized.
        position = node("NewGeometry", -1820, -1040).outputs["Position"]
        relative = node("VectorMath", -1600, -1040)
        relative.operation = "SUBTRACT"
        relative.inputs[1].default_value = xyz(layer["grain_origin_mm"]) * .001
        link(position, relative.inputs[0])
        coords = relative.outputs[0]
    else:
        coords = node("TexCoord", -1600, -1040).outputs["Object"]
    if "grain_axis" in layer:
        # Rotate the physical fibre direction onto the first noise axis.
        rotation = xyz(layer["grain_axis"]).rotation_difference(Vector((1, 0, 0)))
        orient = node("VectorRotate", -1340, -1040)
        orient.rotation_type = "AXIS_ANGLE"
        orient.inputs["Axis"].default_value = rotation.axis
        orient.inputs["Angle"].default_value = rotation.angle
        link(coords, orient.inputs["Vector"])
        stretch = node("VectorMath", -1100, -1040)
        stretch.operation = "MULTIPLY"
        stretch.inputs[1].default_value = (1 / layer["grain_aspect"], 1, 1)
        link(orient.outputs["Vector"], stretch.inputs[0])
        coords = stretch.outputs[0]
    noise = node("TexNoise", -850, -1040)
    noise.inputs["Scale"].default_value = 1000 / layer.get("grain_mm", 1)
    noise.inputs["Detail"].default_value = 3
    link(coords, noise.inputs["Vector"])
    if relief:
        bump = node("Bump", -290, -1280)
        bump.inputs["Distance"].default_value = relief * 1e-6
        link(noise.outputs["Fac"], bump.inputs["Height"])
        normal = bsdf.inputs["Normal"]
        if normal.is_linked:
            link(normal.links[0].from_socket, bump.inputs["Normal"])
        link(bump.outputs["Normal"], normal)
        coat = bsdf.inputs["Coat Normal"]
        if not coat.is_linked:
            link(bump.outputs["Normal"], coat)
    if variation:
        gain = node("Math", -570, -980)
        gain.operation = "MULTIPLY_ADD"
        gain.inputs[1].default_value = 2 * variation
        gain.inputs[2].default_value = -variation
        link(noise.outputs["Fac"], gain.inputs[0])
        add = node("Math", -290, -980)
        add.operation = "ADD"
        add.use_clamp = True
        rough = bsdf.inputs["Roughness"]
        if rough.is_linked:
            link(rough.links[0].from_socket, add.inputs[0])
        else:
            add.inputs[0].default_value = rough.default_value
        link(gain.outputs[0], add.inputs[1])
        link(add.outputs[0], rough)


def apply_finishes(scene, settings, materials):
    # A geometry-only update can introduce additional objects with the same
    # finish. Carry the recipe forward to them even when no plan is resupplied.
    if settings["photo"] is None:
        layers = json.loads(scene.get("mw_layers", "{}"))
    else:
        layers = settings["photo"].get("materials", {})
        if settings["keep"] and settings["update"] and layers != json.loads(scene.get("mw_layers", "{}")):
            raise ValueError("Remove --keep-materials to change a photography plan's finishes")
        unknown = layers.keys() - {m["mw_material"] for m in materials}
        if unknown:
            raise ValueError(f"Unknown finish in photography plan: {sorted(unknown)}")
    scene["mw_layers"] = json.dumps(layers, sort_keys=True)
    if settings["photo"] is not None:
        scene["mw_recipe_origin"] = settings.get("recipe_origin") or "plan"
    for material in materials:
        if material.get("mw_rough"):
            tree = material.node_tree
            attr = tree.nodes.new("ShaderNodeAttribute")
            attr.attribute_name = "_MW_ROUGH"
            bsdf = shader(tree, "BSDF_PRINCIPLED")
            attr.location = bsdf.location.x - 350, bsdf.location.y - 450
            tree.links.new(attr.outputs["Fac"], bsdf.inputs["Roughness"])
        layer = layers.get(material["mw_material"])
        if layer:
            surface_detail(material, layer)
            material["mw_fingerprint"] += ":" + json.dumps(layer, sort_keys=True)


def shader_digest(material):
    """Fingerprint saved top-level shader edits independently of source data."""
    if material is None or material.node_tree is None:
        return "missing"

    def value(socket):
        raw = getattr(socket, "default_value", None)
        if raw is None or isinstance(raw, (str, float, int)):
            return raw
        if hasattr(raw, "name"):
            return raw.name
        return list(raw)

    tree = material.node_tree
    nodes = []
    for node in tree.nodes:
        modes = [getattr(node, key, None) for key in
                 ("operation", "rotation_type", "use_clamp", "blend_type", "mute", "noise_dimensions")]
        nodes.append((node.name, node.bl_idname, modes,
                      [value(s) for s in node.inputs], [value(s) for s in node.outputs]))
    links = [(l.from_node.name, l.from_socket.identifier, l.to_node.name, l.to_socket.identifier)
             for l in tree.links]
    return sha256(json.dumps([sorted(nodes), sorted(links)]).encode()).hexdigest()


def import_model(scene, settings, glb):
    group = collection(scene, "Meshwright • Geometry", "geometry")
    existing = {o["mw_id"]: o for o in group.objects if "mw_id" in o}
    if len(existing) != sum("mw_id" in o for o in group.objects):
        raise ValueError("Duplicate part ID. Move manual copies outside Meshwright geometry.")
    before = set(bpy.data.objects)
    old_materials = set(bpy.data.materials)
    old_images = set(bpy.data.images)
    bpy.ops.import_scene.gltf(filepath=str(glb), import_pack_images=True)
    objects = [o for o in bpy.data.objects if o not in before]
    if not objects or any("mw_id" not in o for o in objects):
        raise RuntimeError("The glTF importer did not retain the Meshwright part IDs")
    reused = set()
    materials = {obj.data: obj.active_material for obj in objects}
    for data, material in materials.items():
        if material.get("mw_rough") and "_MW_ROUGH" not in data.attributes:
            raise RuntimeError("The glTF importer dropped the _MW_ROUGH field")
    apply_finishes(scene, settings, set(materials.values()))
    linked = set()
    # Persist the generated baseline across geometry-only updates. Replacing
    # it with the edited Blender graph would hide a later two-sided change.
    digests = {m: shader_digest(m) for m in set(materials.values())}
    conflicts = []
    replacement = {o["mw_id"]: o for o in objects}
    if not settings["refresh"]:
        for key, old in existing.items():
            baseline = old.get("mw_shader")
            if not baseline:
                continue  # Older exports have no evidence of local edits.
            new = replacement.get(key)
            incoming = materials[new.data] if new is not None else None
            if incoming and old.active_material and old.get("mw_finish") == incoming.get("mw_material") and (
                    settings["keep"] or old.get("mw_fingerprint") == incoming["mw_fingerprint"]):
                continue
            current = old.active_material
            if current not in digests:
                digests[current] = shader_digest(current)
            if baseline != digests[current]:
                conflicts.append(key + (" (removed)" if new is None else ""))
    if conflicts:
        raise ValueError("Saved Blender shader conflicts on " + ", ".join(sorted(conflicts)[:8])
                         + ". Use --keep-materials for matching finishes, or --refresh-materials "
                         "to discard local edits including removed or reassigned parts.")
    overrides = {}
    for obj in objects:
        for old_group in list(obj.users_collection):
            old_group.objects.unlink(obj)
        group.objects.link(obj)
        old = existing.get(obj["mw_id"])
        # Each Meshwright glTF mesh has a single primitive and material. Store
        # its original ID separately to support renamed or replaced materials.
        material = materials[obj.data]
        obj["mw_finish"] = material.get("mw_material", material.name)
        obj["mw_fingerprint"] = material["mw_fingerprint"]
        obj["mw_shader"] = digests[material]
        if old is not None and not settings["refresh"] and old.active_material \
                and old.get("mw_finish") == obj["mw_finish"] \
                and (settings["keep"] or old.get("mw_fingerprint") == obj["mw_fingerprint"]):
            material = old.active_material
            obj["mw_shader"] = old.get("mw_shader", obj["mw_shader"])
            reused.add(material.name)
        if material.name not in overrides:
            key = obj["mw_finish"]
            layer = json.loads(scene["mw_layers"]).get(key, {})
            if material not in digests:
                digests[material] = shader_digest(material)
            changes = sorted(k for k in layer if k not in (
                "grain_origin_mm", "grain_axis", "grain_aspect", "grain_mm", "relief_um", "roughness_variation"))
            warnings = []
            if layer.get("roughness_variation", 0) > .1:
                warnings.append("wide_roughness_range")
            if layer.get("relief_um", 0) > layer.get("grain_mm", 1)*100:
                warnings.append("steep_relief")
            saved = material.name in reused
            edited = saved and digests[material] != obj["mw_shader"]
            if edited:
                warnings.append("saved_shader_edits")
            if saved and material.get("mw_fingerprint") != obj["mw_fingerprint"]:
                warnings.append("saved_material_replaces_incoming")
            overrides[material.name] = dict(
                source=key, recipe=layer, recipe_origin=scene.get("mw_recipe_origin") if layer else None,
                replaces=changes, roughness_field=bool(material.get("mw_rough")),
                grain_frame=("world" if "grain_origin_mm" in layer else "local")
                            if layer.get("relief_um") or layer.get("roughness_variation") else None,
                saved=saved, warnings=warnings, shader_digest=digests[material])
        if obj.data not in linked:
            obj.data.materials[0] = material
            linked.add(obj.data)
        elif obj.active_material != material:
            obj.material_slots[0].link = "OBJECT"
            obj.active_material = material
    # Keep user objects parented to regenerated geometry on their parent.
    removed = set(existing.values())
    for child in before - removed:
        if child.parent in removed:
            transform = child.matrix_world.copy()
            child.parent = replacement.get(child.parent["mw_id"])
            child.matrix_world = transform
    old_meshes = {o.data for o in removed}
    bpy.data.batch_remove(ids=removed)
    # Restrict cleanup to the generated datablocks so user data stays intact.
    for pool, candidates in [(bpy.data.meshes, old_meshes),
                             (bpy.data.materials, set(bpy.data.materials) - old_materials),
                             (bpy.data.images, set(bpy.data.images) - old_images)]:
        for item in candidates:
            if not item.users:
                pool.remove(item)
    for obj in objects:
        obj.name = obj["mw_id"]
    bpy.context.view_layer.update()
    return objects, len(reused), overrides


def import_grooms(scene, work, batches, objects):
    """Attach the Rust compiler's packed local controls to their animated hosts."""
    group = collection(scene, "Meshwright • Strands", "strands")
    for old in list(group.objects):
        if old.get("mw_groom"):
            data, material = old.data, old.active_material
            bpy.data.objects.remove(old, do_unlink=True)
            if not data.users:
                bpy.data.hair_curves.remove(data)
            if material and not material.users:
                bpy.data.materials.remove(material)
    if not batches:
        return
    import numpy as np
    hosts = {obj["mw_id"]: obj for obj in objects}
    for batch in batches:
        count = batch["count"]
        if count == 0:
            continue
        rows = np.memmap(work / batch["file"], dtype="<f4", mode="r", shape=(count, 20))
        name = "Strands • " + batch["host"]
        data = bpy.data.hair_curves.new(name)
        data.add_curves([4] * count)
        obj = bpy.data.objects.new(name, data)
        group.objects.link(obj)
        obj.parent = hosts[batch["host"]]
        obj["mw_groom"] = True
        # Match the glTF importer's Y-up → Z-up basis change, before parenting.
        points = rows[:, :12].reshape(-1, 3)[:, [0, 2, 1]]
        points[:, 1] *= -1
        data.attributes["position"].data.foreach_set("vector", points.ravel())
        data.attributes.new("radius", "FLOAT", "POINT").data.foreach_set(
            "value", rows[:, 12:16].ravel())
        data.attributes.new("pigment", "FLOAT_COLOR", "CURVE").data.foreach_set(
            "color", rows[:, 16:20].ravel())
        material = bpy.data.materials.new(name)
        material.use_nodes = True
        tree = material.node_tree
        bsdf = shader(tree, "BSDF_PRINCIPLED")
        bsdf.inputs["Roughness"].default_value = batch["roughness"]
        bsdf.inputs["Sheen Weight"].default_value = 0.16
        bsdf.inputs["Specular IOR Level"].default_value = 0.26
        attr = tree.nodes.new("ShaderNodeAttribute")
        attr.attribute_name = "pigment"
        attr.location = bsdf.location.x - 350, bsdf.location.y
        tree.links.new(attr.outputs["Color"], bsdf.inputs["Base Color"])
        data.materials.append(material)


def bounds(objects):
    points = [obj.matrix_world @ Vector(corner) for obj in objects
              if obj.type == "MESH" for corner in obj.bound_box]
    low = Vector(map(min, zip(*points)))
    high = Vector(map(max, zip(*points)))
    return points, (low+high)*0.5, max(high-low), low.z


def xyz(vec):
    return Vector((vec[0], -vec[2], vec[1]))


def selection(objects, part):
    if part is None:
        return objects
    found = [obj for obj in objects if obj["mw_id"] == part]
    if not found:
        found = [obj for obj in objects if obj["mw_id"].startswith(part + "[")]
    if not found:
        raise ValueError(f"Unknown camera target part: {part}")
    return found


def frame(scene, group, dimensions, settings, objects):
    points, center, size, _ = dimensions
    optics = (settings["photo"] or {}).get("camera", {})
    if "subject" in optics:
        points, center, _, _ = bounds(selection(objects, optics["subject"]))
    data = bpy.data.cameras.new("Meshwright camera")
    cam = bpy.data.objects.new(data.name, data)
    group.objects.link(cam)
    cam["mw_rig"] = True
    scene.camera = cam
    data.sensor_fit = "HORIZONTAL"
    data.sensor_width = optics.get("sensor_mm", 36)
    data.clip_start = max(0.00001, size*0.0001)
    view = settings["view"]
    if view:
        if "viewport" in view:
            # Browser pan uses normalized device coordinates. Blender shifts
            # the sensor in units of its horizontal extent on both axes.
            x, y = view["viewport"]["pan"]
            data.shift_x = -x / 2
            data.shift_y = -y * settings["height"] / (2 * settings["width"])
        cam.location = xyz(view["position"])
        forward = (xyz(view["target"])-cam.location).normalized()
        right = forward.cross(xyz(view.get("up", (0, 1, 0)))).normalized()
        if not right.length:
            raise ValueError("Invalid camera direction or up vector")
        cam.rotation_euler = Matrix((right, right.cross(forward), -forward)).transposed().to_euler()
        if view.get("projection") == "orthographic":
            data.type = "ORTHO"
            data.ortho_scale = view.get("span", 1)
            if not view.get("clip_at_eye"):
                data.clip_start = -2*size
        else:
            data.angle = radians(view.get("fov", 45))
    else:
        az, el = map(radians, settings["angle"])
        eye = Vector((sin(az)*cos(el), -cos(az)*cos(el), sin(el)))
        rotation = (-eye).to_track_quat("-Z", "Y")
        cam.rotation_euler = rotation.to_euler()
        data.lens = optics.get("lens_mm", 60)
        margin = optics.get("margin", 1.12)
        aspect = settings["width"]/settings["height"]
        local = (rotation.inverted() @ (p-center) for p in points)
        distance = max(p.z+margin*max(abs(p.x), aspect*abs(p.y))/tan(data.angle/2) for p in local)
        cam.location = center + distance * eye
    data.clip_end = (center-cam.location).length + 100*size
    if view or settings["photo"] is not None:
        scene.view_settings.exposure = optics.get("exposure", (view or {}).get("exposure", 0))
    if "f_stop" in optics:
        target = xyz(view["target"]) if view else center
        if "focus" in optics:
            _, target, _, _ = bounds(selection(objects, optics["focus"]))
        # A focus plane is perpendicular to the optical axis. Euclidean
        # distance only gives the correct result for a centered subject.
        axis = cam.rotation_euler.to_matrix() @ Vector((0, 0, -1))
        depth = axis.dot(target - cam.location)
        if depth <= data.clip_start:
            raise ValueError("Camera focus is behind the near clipping plane")
        data.dof.use_dof = True
        data.dof.focus_distance = depth
        data.dof.aperture_fstop = optics["f_stop"]
        data.dof.aperture_blades = optics.get("blades", 0)


def environment(scene, settings):
    if not settings["update"] or settings["reframe"]:
        scene.world = bpy.data.worlds.new("Meshwright studio")
    world = scene.world
    world.use_nodes = True
    tree = world.node_tree
    background = shader(tree, "BACKGROUND")
    if settings["hdr"]:
        node = tree.nodes.new("ShaderNodeTexEnvironment")
        node.location = (-400, 0)
        node.image = bpy.data.images.load(settings["hdr"])
        node.image.pack()
        tree.links.new(node.outputs["Color"], background.inputs["Color"])
        background.inputs["Strength"].default_value = 0.65
    else:
        background.inputs["Color"].default_value = (0.78, 0.83, 0.93, 1)
        background.inputs["Strength"].default_value = {
            "automotive": 0.12, "product": 0.45, "softbox": 0.85}[settings["studio"]]
    if "ambient" in (settings["photo"] or {}):
        background.inputs["Strength"].default_value = settings["photo"]["ambient"]


def fog(group, name, box):
    """Bound a homogeneous world-space medium without adding a surface shader."""
    mesh = bpy.data.meshes.new(name)
    x, y, z = (s / 2 for s in box["size"])
    corners = [xyz((i, j, k)) for k in (-z, z) for j in (-y, y) for i in (-x, x)]
    mesh.from_pydata(corners, [], [(0, 2, 3, 1), (4, 5, 7, 6), (0, 1, 5, 4),
                                  (2, 6, 7, 3), (0, 4, 6, 2), (1, 3, 7, 5)])
    obj = bpy.data.objects.new(name, mesh)
    group.objects.link(obj)
    obj["mw_rig"] = True
    obj["mw_fog"] = True
    obj.location = xyz(box["center"])
    obj.display_type = "WIRE"
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    tree = material.node_tree
    tree.nodes.clear()
    volume = tree.nodes.new("ShaderNodeVolumePrincipled")
    volume.inputs["Density"].default_value = box["density"]
    volume.inputs["Color"].default_value = (*box.get("color", (1, 1, 1)), 1)
    volume.inputs["Anisotropy"].default_value = box.get("anisotropy", 0)
    volume.inputs["Emission Strength"].default_value = box.get("glow", 0)
    volume.inputs["Emission Color"].default_value = (*box.get("emission", (1, 1, 1)), 1)
    output = tree.nodes.new("ShaderNodeOutputMaterial")
    output.location.x = 340
    tree.links.new(volume.outputs["Volume"], output.inputs["Volume"])
    mesh.materials.append(material)


def studio(scene, group, dimensions, settings):
    _, center, size, bottom = dimensions
    car = settings["studio"] == "automotive"
    soft = settings["studio"] == "softbox"

    def area(name, offset, width, height, power, color, roll=0):
        light = bpy.data.lights.new(name, "AREA")
        light.shape = "RECTANGLE"
        light.size, light.size_y = width*size, height*size
        light.energy = power*size**2
        light.color = color
        obj = bpy.data.objects.new(name, light)
        group.objects.link(obj)
        obj["mw_rig"] = True
        obj.location = center + Vector(offset)*size
        rotation = (center-obj.location).to_track_quat("-Z", "Y")
        obj.rotation_euler = (rotation.to_matrix() @ Matrix.Rotation(radians(roll), 3, "Z")).to_euler()

    lights = (settings["photo"] or {}).get("lights")
    if lights is not None:
        for i, light in enumerate(lights):
            area(f"Panel {i+1}", xyz(light["offset"]), *light["size"], light["power"],
                 light.get("color", (1, 1, 1)), light.get("roll", 0))
    else:
        area("Key • silk", (-0.9, -0.85, 1.25), 2 if soft else 1.3, 0.45 if car else 1.1,
             47, (1, 0.91, 0.79))
        area("Fill • cool", (1.3, -0.4, 0.55), 0.9, 1.45, 16, (0.75, 0.87, 1))
        area("Rim • strip", (0.2, 1, 1.1), 2.2, 0.16 if car else 0.44, 44, (0.9, 0.95, 1))
        if car:
            area("Roof • strip", (0, 0.1, 1.8), 0.24, 3.2, 32, (1, 1, 1))
    for i, box in enumerate((settings["photo"] or {}).get("volumes", [])):
        fog(group, f"Fog {i+1}", box)
    # A continuous curved sweep avoids a hard horizon behind tall assets.
    surface = (settings["photo"] or {}).get("floor", {})
    if surface.get("ground") is False:
        return
    mesh = bpy.data.meshes.new("Studio sweep")
    arc = [(1.6+sin(radians(a)), 1-cos(radians(a))) for a in range(0, 91, 5)]
    profile = [(-50, 0), *arc, (2.6, 50)]
    if not surface.get("backdrop", True):
        profile = [(-50, 0), (50, 0)]
    vertices = [(x*size, y*size, z*size) for y, z in profile for x in (-50, 50)]
    mesh.from_pydata(vertices, [], [(i, i+1, i+3, i+2) for i in range(0, len(vertices)-2, 2)])
    for poly in mesh.polygons:
        poly.use_smooth = True
    floor = bpy.data.objects.new(mesh.name, mesh)
    group.objects.link(floor)
    floor["mw_rig"] = True
    floor["mw_floor"] = True
    floor.location = (center.x, center.y, surface.get("floor_y", bottom-size*0.0001))
    floor.rotation_euler.z = scene.camera.rotation_euler.z
    floor.hide_render = settings["transparent"]
    mat = bpy.data.materials.new("Studio floor")
    mat.use_nodes = True
    bsdf = shader(mat.node_tree, "BSDF_PRINCIPLED")
    grey = 0.024 if car else 0.64 if soft else 0.29
    color = surface.get("ground", True)
    if color is True:
        color = (grey, grey, grey)
    bsdf.inputs["Base Color"].default_value = (*color, 1)
    bsdf.inputs["Roughness"].default_value = surface.get("roughness", 0.32 if car else 0.65)
    mesh.materials.append(mat)


def device(scene, gpu):
    scene.cycles.device = "CPU"
    if gpu:
        prefs = bpy.context.preferences.addons["cycles"].preferences
        for kind in ("METAL", "OPTIX", "CUDA", "HIP", "ONEAPI"):
            try:
                prefs.compute_device_type = kind
            except TypeError:
                continue
            prefs.refresh_devices()
            if any(d.type == kind for d in prefs.devices):
                for d in prefs.devices:
                    d.use = d.type == kind
                scene.cycles.device = "GPU"
                return kind
    return "CPU"


def run(work, settings):
    if not settings["update"]:
        bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    if settings["update"] and scene.get("mw_source") != settings["source"]:
        raise ValueError("This scene belongs to another source or was not exported by Meshwright")
    scene["mw_source"] = settings["source"]
    scene.render.engine = "CYCLES"
    scene.unit_settings.system = "METRIC"
    objects, reused, overrides = import_model(scene, settings, work / "scene.glb")
    import_grooms(scene, work, settings["grooms"], objects)
    group = collection(scene, "Meshwright • Studio", "studio")
    if not settings["update"] or settings["reframe"]:
        for obj in list(group.objects):
            if obj.get("mw_rig"):
                bpy.data.objects.remove(obj, do_unlink=True)
        dimensions = bounds(objects)
        frame(scene, group, dimensions, settings, objects)
        studio(scene, group, dimensions, settings)
        environment(scene, settings)
    elif settings["hdr"]:
        environment(scene, settings)
    for obj in group.objects:
        if obj.get("mw_floor"):
            obj.hide_render = settings["transparent"]
    scene.render.film_transparent = settings["transparent"]
    scene.render.resolution_x = settings["width"]
    scene.render.resolution_y = settings["height"]
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGBA" if settings["transparent"] else "RGB"
    scene.cycles.samples = settings["samples"]
    scene.cycles.use_denoising = True
    engine = device(scene, settings["gpu"])
    if settings["shot"]:
        scene.render.filepath = settings["shot"]
        bpy.ops.render.render(write_still=True)
        scene.render.filepath = settings["png"]
    bpy.ops.wm.save_as_mainfile(filepath=settings["staged"], relative_remap=False)
    images = {node.image for obj in objects if obj.active_material.node_tree
              for node in obj.active_material.node_tree.nodes
              if node.type == "TEX_IMAGE" and node.image and node.image.packed_file}
    lens = scene.camera.data if scene.camera and scene.camera.type == "CAMERA" else None
    optics = None if lens is None else dict(
        projection=lens.type, lens_mm=lens.lens, sensor_mm=lens.sensor_width,
        f_stop=lens.dof.aperture_fstop if lens.dof.use_dof else None,
        focus_m=lens.dof.focus_distance if lens.dof.use_dof else None)
    report = dict(camera=optics, blender=bpy.app.version_string, device=engine, parts=len(objects),
                  materials=len({obj.active_material for obj in objects}),
                  packed_textures=len(images), reused_materials=reused, finish_overrides=overrides)
    (work / "result.json").write_text(json.dumps(report), encoding="utf-8")


config = Path(sys.argv[sys.argv.index("--") + 1])
run(config.parent, json.loads(config.read_text(encoding="utf-8")))
