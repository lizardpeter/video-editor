"""Local, shot-by-shot person isolation for the video editor. See docs/production.md."""
import argparse
from fractions import Fraction
import json
import math
from pathlib import Path
import struct
import subprocess as sp
import tempfile

import cv2 as cv
import numpy as np

LIMIT = 128 * 1024 * 1024


def probe(source):
    info = json.loads(sp.check_output([
        "ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
        "stream=width,height,avg_frame_rate,time_base:stream_side_data=rotation:"
        "frame=best_effort_timestamp", "-of", "json", str(source)
    ]))
    stream, = info["streams"]
    if any(s.get("rotation", 0) for s in stream.get("side_data_list", [])):
        raise ValueError("Bake rotation into the shot before matting")
    fps = Fraction(stream["avg_frame_rate"])
    times = [int(f["best_effort_timestamp"]) for f in info["frames"]]
    if not times or not 0 < fps <= 240:
        raise ValueError("Expected a nonempty shot at up to 240 fps")
    step = 1 / (fps * Fraction(stream["time_base"]))
    if any(abs(t - times[0] - i * step) > 1 for i, t in enumerate(times)):
        raise ValueError("Trim to a constant frame rate before matting")
    return stream["width"], stream["height"], fps, len(times)


def alpha(mask, grow, feather, invert):
    if not np.isfinite(mask).all():
        raise ValueError("Model returned invalid alpha")
    mask = np.clip(mask, 0, 1)
    if grow:
        size = 2 * abs(grow) + 1
        kernel = cv.getStructuringElement(cv.MORPH_ELLIPSE, (size, size))
        mask = (cv.dilate if grow > 0 else cv.erode)(mask, kernel)
    if feather:
        mask = cv.GaussianBlur(mask, (0, 0), feather)
    a = np.rint(mask * 255).astype(np.uint8)
    return 255 - a if invert else a


def frames(args, w, h, count):
    import onnxruntime as ort

    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 3
    net = ort.InferenceSession(str(args.model), sess_options=opts, providers=["CPUExecutionProvider"])
    ratio = args.ratio or min(1, 480 / max(w, h))
    inputs = {"downsample_ratio": np.array([ratio], np.float32)}
    for i in range(1, 5):
        inputs[f"r{i}i"] = np.zeros((1, 1, 1, 1), np.float32)
    outputs = ["pha", "r1o", "r2o", "r3o", "r4o"]
    command = ["ffmpeg", "-v", "error", "-xerror", "-nostdin", "-i", str(args.source),
               "-map", "0:v:0", "-vsync", "0", "-pix_fmt", "bgr24", "-f", "rawvideo", "-"]
    with sp.Popen(command, stdout=sp.PIPE) as reader:
        try:
            for index in range(count):
                raw = reader.stdout.read(w * h * 3)
                if len(raw) != w * h * 3:
                    raise ValueError(f"Short decode at frame {index}")
                image = np.frombuffer(raw, np.uint8).reshape(h, w, 3)
                inputs["src"] = cv.dnn.blobFromImage(image, 1 / 255, swapRB=True)
                mask, *state = net.run(outputs, inputs)
                for i, tensor in enumerate(state, 1):
                    inputs[f"r{i}i"] = tensor
                # Preserve plate colors so semi-transparent edges match the original.
                rgba = cv.cvtColor(image, cv.COLOR_BGR2BGRA)
                rgba[:, :, 3] = alpha(mask[0, 0], args.grow, args.feather, args.invert)
                yield rgba
            if reader.stdout.read(1) or reader.wait():
                raise ValueError("Decode failed or frame count mismatch")
        finally:
            if reader.poll() is None:
                reader.kill()


def u24(n):
    return n.to_bytes(3, "little")


def chunk(tag, data):
    return tag + struct.pack("<I", len(data)) + data + bytes(len(data) % 2)


def webp(path, images, w, h, fps, count):
    if w * h * 4 * count > LIMIT or count > 10000 or max(w, h) > 16384:
        raise ValueError("Exceeds animated image budget. Use .mov or a shorter shot")
    size = u24(w - 1) + u24(h - 1)
    with path.open("wb") as f:
        f.write(b"RIFF\0\0\0\0WEBP")
        f.write(chunk(b"VP8X", bytes([0x12, 0, 0, 0]) + size))
        f.write(chunk(b"ANIM", bytes(6)))
        start = 0
        for i, image in enumerate(images, 1):
            ok, data = cv.imencode(".webp", image, [cv.IMWRITE_WEBP_QUALITY, 101])
            encoded = data.tobytes() if ok else b""
            if encoded[12:16] != b"VP8L":
                raise ValueError("OpenCV lossless WebP encoder required")
            # The editor samples at each frame start. Never delay that boundary.
            boundary = i * 1000 / fps
            end = math.ceil(boundary) if i == count else math.floor(boundary)
            header = bytes(6) + size + u24(end - start) + b"\x02"  # replace, no blend
            f.write(chunk(b"ANMF", header + encoded[12:]))
            if f.tell() > LIMIT:
                raise ValueError("Encoded WebP exceeds 128 MiB")
            start = end
        length = f.tell() - 8
        f.seek(4)
        f.write(struct.pack("<I", length))


def mov(path, images, w, h, fps):
    command = ["ffmpeg", "-v", "error", "-n", "-f", "rawvideo", "-pix_fmt", "bgra",
               "-s", f"{w}x{h}", "-r", str(fps), "-i", "-", "-an", "-c:v", "qtrle",
               "-pix_fmt", "argb", "-threads", "2", str(path)]
    with sp.Popen(command, stdin=sp.PIPE) as writer:
        for image in images:
            writer.stdin.write(image)
        writer.stdin.close()
        if writer.wait():
            raise ValueError("Alpha MOV encode failed")


def overlay(args, fps, count):
    """Build an unapplied edit batch for the selected source window."""
    root = args.project.resolve().parent
    project = json.loads(args.project.read_text(encoding="utf-8"))
    clip = next((c for c in project["clips"] if c["id"] == args.clip), None)
    if clip is None:
        raise ValueError("Unknown source clip")
    source = project["assets"][clip["asset"]]
    if source["kind"] != "video" or (root / source["path"]).resolve() != args.source:
        raise ValueError("Select the original video file of the chosen clip")
    if any(e.get("edge") for e in clip.get("effects", [])):
        raise ValueError("Add a cutout before pairing transitions or import it manually")
    if args.track < clip["track"] + 2:
        raise ValueError("Leave a track between source and cutout for titles")
    for c in project["clips"]:
        if (c["track"] == args.track and c["start"] < clip["start"] + clip["duration"]
                and clip["start"] < c["start"] + c["duration"]):
            raise ValueError("Target track occupied during this shot")
    duration = math.ceil(count * 240000 / fps)
    if clip["source_in"] + clip["duration"] > duration:
        raise ValueError("Not enough media to cover the clip")
    name = args.clip + ("-background" if args.invert else "-person")
    if name in project["assets"] or any(c["id"] == name for c in project["clips"]):
        raise ValueError("This cutout is already present")
    path = args.output.resolve().relative_to(root).as_posix()
    asset = dict(path=path, kind="video", has_audio=False, duration=duration)
    window = {k: clip[k] for k in ("id", "asset", "start", "source_in", "duration", "track")}
    upper = dict(clip, id=name, asset=name, track=args.track, gain=0)
    upper.pop("audio_effects", None)
    return [dict(op="assert_clip_window", **window), dict(op="add_asset", id=name, asset=asset),
            dict(op="add_clip", clip=upper)]


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("output", type=Path, help="New silent .mov or short .webp")
    p.add_argument("--model", type=Path, required=True, help="RVM FP32 ONNX model")
    p.add_argument("--ratio", type=float, help="Analysis scale in (0,1], default 480px long side")
    p.add_argument("--grow", type=int, default=0, help="Expand (+) or contract (-) in pixels")
    p.add_argument("--feather", type=float, default=0, help="Blur sigma in pixels")
    p.add_argument("--invert", action="store_true", help="Keep background instead of people")
    p.add_argument("--project", type=Path, help="Write a project edit batch to stdout")
    p.add_argument("--clip", help="Clip ID to duplicate as a silent overlay")
    p.add_argument("--track", type=int, help="Empty track above the title")
    args = p.parse_args()
    if sum(v is not None for v in (args.project, args.clip, args.track)) not in (0, 3):
        p.error("Use --project, --clip and --track together")
    if args.ratio is not None and not 0 < args.ratio <= 1:
        p.error("Use a ratio in (0,1]")
    if abs(args.grow) > 64 or not 0 <= args.feather <= 64:
        p.error("Grow and feather are limited to 64 pixels, feather must be nonnegative")
    ext = args.output.suffix.lower()
    if ext not in (".mov", ".webp") or args.output.exists():
        p.error("Choose a new .mov or .webp path")
    cv.setNumThreads(2)
    args.source = args.source.resolve(strict=True)
    w, h, fps, count = probe(args.source)
    batch = overlay(args, fps, count) if args.project else None
    with tempfile.TemporaryDirectory(dir=args.output.parent) as tmp:
        path = Path(tmp) / ("alpha" + ext)
        images = frames(args, w, h, count)
        try:
            if ext == ".mov":
                mov(path, images, w, h, fps)
            else:
                webp(path, images, w, h, fps, count)
        finally:
            images.close()
        args.output.hardlink_to(path)
    print(json.dumps(batch or dict(path=str(args.output), frames=count, fps=str(fps), width=w, height=h)))


if __name__ == "__main__":
    main()
