"""Render a LingMo-exported STL with Blender Cycles for an honest comparison.

Usage:
  blender -b --python render_flange.py -- <model.stl> <out.png> [width] [height]

The camera settings mirror LingMo's `iso` orthographic view as closely as
possible: eye direction (1, -1, 1), Z up, same framing margin and resolution.
Blender uses a Principled BSDF metal material and a key/fill/rim area-light
studio; it is not a pixel-identical scene, but the model, camera, output size,
base color, metallic and roughness are shared.
"""

import math
import sys
import time
from pathlib import Path

import bpy
from mathutils import Matrix, Vector


def srgb_channel_to_linear(value: float) -> float:
    if value <= 0.04045:
        return value / 12.92
    return ((value + 0.055) / 1.055) ** 2.4


def hex_linear(hex_color: str):
    value = hex_color.lstrip("#")
    channels = [int(value[i : i + 2], 16) / 255.0 for i in (0, 2, 4)]
    return tuple(srgb_channel_to_linear(channel) for channel in channels)


def main():
    args = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    if len(args) < 2:
        raise SystemExit("usage: render_flange.py -- <model.stl> <out.png> [width height]")
    model_path = Path(args[0]).resolve()
    output_path = Path(args[1]).resolve()
    width = int(args[2]) if len(args) > 2 else 1200
    height = int(args[3]) if len(args) > 3 else 900

    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene

    # Import LingMo's STL in millimeters, then scale to meters for sensible
    # Cycles light powers and camera distances.
    bpy.ops.wm.stl_import(
        filepath=str(model_path),
        global_scale=0.001,
        forward_axis="Y",
        up_axis="Z",
    )
    obj = bpy.context.selected_objects[0]
    obj.name = "LingMoFlange"

    # Approximate LingMo's 30-degree crease normals.
    bpy.context.view_layer.objects.active = obj
    obj.select_set(True)
    bpy.ops.object.shade_smooth_by_angle(angle=math.radians(30.0))

    # Material mirrors LingMo's `metal` preset: base color #5b8def,
    # metallic 0.85, roughness 0.28.
    base_rgb = hex_linear("#5b8def")
    material = bpy.data.materials.new("LingMoMetal")
    material.use_nodes = True
    bsdf = material.node_tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*base_rgb, 1.0)
    bsdf.inputs["Metallic"].default_value = 0.85
    bsdf.inputs["Roughness"].default_value = 0.28
    obj.data.materials.clear()
    obj.data.materials.append(material)
    for polygon in obj.data.polygons:
        polygon.material_index = 0

    vertices = [obj.matrix_world @ vertex.co for vertex in obj.data.vertices]
    if not vertices:
        raise SystemExit("empty mesh")

    # LingMo iso camera: eye (1,-1,1), forward = -eye, up = +Z.
    eye = Vector((1.0, -1.0, 1.0)).normalized()
    forward = -eye
    world_up = Vector((0.0, 0.0, 1.0))
    right = forward.cross(world_up).normalized()
    cam_up = right.cross(forward).normalized()

    us = [point.dot(right) for point in vertices]
    vs = [point.dot(cam_up) for point in vertices]
    span_u = max(us) - min(us)
    span_v = max(vs) - min(vs)
    margin = 0.085
    ortho_scale = max(span_u, span_v * width / height) / (1.0 - 2.0 * margin)
    center_u = (min(us) + max(us)) * 0.5
    center_v = (min(vs) + max(vs)) * 0.5
    center_depth = sum(point.dot(forward) for point in vertices) / len(vertices)
    target = right * center_u + cam_up * center_v + forward * center_depth

    max_dim = max(
        max(point[i] for point in vertices) - min(point[i] for point in vertices)
        for i in range(3)
    )
    distance = max_dim * 3.5

    camera_data = bpy.data.cameras.new("LingMoBenchCamera")
    camera_data.type = "ORTHO"
    camera_data.ortho_scale = ortho_scale
    camera_data.clip_start = max_dim * 0.01
    camera_data.clip_end = distance + max_dim * 3.0
    camera = bpy.data.objects.new("LingMoBenchCamera", camera_data)
    bpy.context.collection.objects.link(camera)
    scene.camera = camera
    rotation = Matrix((right, cam_up, eye)).transposed().to_4x4()
    camera.matrix_world = Matrix.Translation(target + eye * distance) @ rotation

    # World: camera rays see LingMo's flat background, while lighting/reflection
    # rays see a darker gray environment, matching LingMo's separation between
    # background and reflection environment.
    world = bpy.data.worlds.new("LingMoBenchWorld")
    world.use_nodes = True
    nodes = world.node_tree.nodes
    links = world.node_tree.links
    nodes.clear()
    light_path = nodes.new("ShaderNodeLightPath")
    background = nodes.new("ShaderNodeBackground")
    background.inputs["Color"].default_value = (*hex_linear("#8a909a"), 1.0)
    background.inputs["Strength"].default_value = 0.8
    camera_background = nodes.new("ShaderNodeBackground")
    camera_background.inputs["Color"].default_value = (*hex_linear("#f4f6fb"), 1.0)
    camera_background.inputs["Strength"].default_value = 1.0
    mix = nodes.new("ShaderNodeMixShader")
    links.new(light_path.outputs["Is Camera Ray"], mix.inputs[0])
    links.new(background.outputs["Background"], mix.inputs[1])
    links.new(camera_background.outputs["Background"], mix.inputs[2])
    world_output = nodes.new("ShaderNodeOutputWorld")
    links.new(mix.outputs["Shader"], world_output.inputs["Surface"])
    scene.world = world

    def add_area(name, direction, energy, size, color):
        light_data = bpy.data.lights.new(name, "AREA")
        light_data.energy = energy
        light_data.shape = "RECTANGLE"
        light_data.size = size
        light_data.size_y = size
        light_data.color = color
        light = bpy.data.objects.new(name, light_data)
        bpy.context.collection.objects.link(light)
        light.location = target + direction * (max_dim * 2.8)
        light.rotation_mode = "QUATERNION"
        light.rotation_quaternion = (-direction).to_track_quat("-Z", "Y")
        return light

    key_dir = (-0.42 * right + 0.62 * cam_up - 0.68 * forward).normalized()
    fill_dir = (0.62 * right + 0.18 * cam_up - 0.32 * forward).normalized()
    rim_dir = (-0.15 * right + 0.45 * cam_up + 0.82 * forward).normalized()
    add_area("Key", key_dir, 2.0, max_dim * 1.6, (1.0, 0.98, 0.94))
    add_area("Fill", fill_dir, 0.5, max_dim * 1.8, (0.80, 0.88, 1.0))
    add_area("Rim", rim_dir, 1.2, max_dim * 1.2, (1.0, 1.0, 1.0))

    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 64
    scene.cycles.use_denoising = True
    scene.render.resolution_x = width
    scene.render.resolution_y = height
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.film_transparent = False
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.look = "None"
    scene.view_settings.exposure = 0.0
    scene.view_settings.gamma = 1.0
    scene.render.filepath = str(output_path)

    start = time.perf_counter()
    bpy.ops.render.render(write_still=True)
    elapsed = time.perf_counter() - start
    print(f"RENDER_SECONDS {elapsed:.3f}")
    print(f"OUTPUT {output_path}")


if __name__ == "__main__":
    main()
