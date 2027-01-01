"""Render a transparent, editable title pass with Blender 4.3 or later."""
import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

parser = argparse.ArgumentParser()
parser.add_argument("spec", type=Path)
parser.add_argument("output", type=Path)
parser.add_argument("--scene-only", action="store_true")
parser.add_argument("--ffmpeg", default="ffmpeg")
args = parser.parse_args(sys.argv[sys.argv.index("--") + 1:])
spec = json.loads(args.spec.read_text())
dest = args.output.resolve()
dest.mkdir(parents=True, exist_ok=False)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.cycles.samples = spec.get("samples", 16)
scene.cycles.use_denoising = spec.get("denoise", False)
scene.cycles.max_bounces = 3
scene.render.resolution_percentage = 100
scene.render.resolution_x = spec["width"]
scene.render.resolution_y = spec["height"]
scene.render.fps = spec["fps"]
scene.frame_end = spec["frames"]
scene.render.film_transparent = True
scene.render.use_motion_blur = True
scene.render.motion_blur_shutter = 0.45
scene.render.image_settings.file_format = "PNG"
scene.render.image_settings.color_mode = "RGBA"
scene.render.filepath = "//frame-"
world = bpy.data.worlds.new("Studio")
world.color = (0.18, 0.19, 0.25)
scene.world = world

bpy.ops.object.text_add()
title = bpy.context.object
font = title.data
font.body = spec["text"]
font.align_x = font.align_y = "CENTER"
if spec.get("font"):
    font.font = bpy.data.fonts.load(str((args.spec.parent / spec["font"]).resolve()))
    font.font.pack()
font.extrude = spec.get("depth", 0.1)
font.bevel_depth = spec.get("bevel", 0.012)
font.bevel_resolution = 4
bpy.context.view_layer.update()
title.scale *= 1.68 / max(title.dimensions.x, 0.01)
mat = bpy.data.materials.new("Metal")
mat.use_nodes = True
inputs = mat.node_tree.nodes["Principled BSDF"].inputs
inputs["Base Color"].default_value = (*spec["color"], 1)
inputs["Metallic"].default_value = 0.81
inputs["Roughness"].default_value = 0.24
title.data.materials.append(mat)


def aim(obj, point):
    back = (obj.location - Vector(point)).normalized()
    right = Vector((0, 1, 0)).cross(back).normalized()
    up = back.cross(right)
    obj.rotation_euler = Matrix((right, up, back)).transposed().to_euler()


for pos, rgb, watts, size in [
    ((-2, 2, 2), (0.4, 0.65, 1), 260, 2.6),
    ((1, -1.7, 2.7), (1, 0.25, 0.06), 220, 2.3),
    ((1.8, 1.3, -1), (0.28, 0.55, 1), 160, 1.2),
    ((0, 0.5, 3), (1, 1, 1), 80, 1.6),
]:
    bpy.ops.object.light_add(type="AREA", location=pos)
    light = bpy.context.object
    aim(light, (0, 0, 0))
    light.data.energy = watts
    light.data.size = size
    light.data.color = rgb

bpy.ops.object.camera_add()
camera = scene.camera = bpy.context.object
camera.data.lens = spec.get("lens", 50)
camera.data.clip_start = 0.01
for frame, x, y, z in spec["camera"]:
    camera.location = (x, y, z)
    aim(camera, spec.get("target", [0, 0, 0]))
    for prop in ("location", "rotation_euler"):
        camera.keyframe_insert(data_path=prop, frame=frame)
scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath=str(dest / "title.blend"))
if not args.scene_only:
    exe = shutil.which(args.ffmpeg)
    if not exe:
        raise RuntimeError("Install FFmpeg or pass --ffmpeg /path/to/ffmpeg")
    bpy.ops.render.render(animation=True)
    subprocess.run([exe, "-nostdin", "-loglevel", "error", "-n", "-framerate",
                    str(scene.render.fps), "-start_number", "1", "-i",
                    str(dest / "frame-%04d.png"), "-c:v", "qtrle", "-pix_fmt", "argb",
                    str(dest / "title.mov")], check=True)
