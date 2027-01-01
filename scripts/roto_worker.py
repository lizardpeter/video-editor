"""Streaming CPU segmentation worker embedded by the native rotoscope command."""
import hashlib
import json
from pathlib import Path
import sys

import cv2 as cv
import numpy as np

SHA256 = "e24338a717c1b7ad8d159666677ef400babb7f33b8ad60c4d96db4ecf694cd25"
SIZE = 512


class Segmenter:
    def __init__(self, path):
        from ai_edge_litert.interpreter import Interpreter

        data = Path(path).read_bytes()
        if hashlib.sha256(data).hexdigest() != SHA256:
            raise ValueError("Expected MediaPipe MagicTouch float32 v1")
        self.model = Interpreter(model_content=data, num_threads=3)
        self.model.allocate_tensors()
        self.src = self.model.get_input_details()[0]["index"]
        self.dst = self.model.get_output_details()[0]["index"]

    def __call__(self, rgb, point):
        image = cv.resize(rgb, (SIZE, SIZE), interpolation=cv.INTER_LINEAR)
        hint = np.zeros((SIZE, SIZE), np.uint8)
        h, w = rgb.shape[:2]
        xy = (int(point[0] * SIZE / w), int(point[1] * SIZE / h))
        cv.circle(hint, xy, 1, 255, -1)
        tensor = np.dstack((image, hint)).astype(np.float32) / 255
        self.model.set_tensor(self.src, tensor[None])
        self.model.invoke()
        conf = self.model.get_tensor(self.dst)[0, :, :, 0]
        if not np.isfinite(conf).all():
            raise ValueError("Nonfinite model result")
        return np.clip((cv.resize(conf, (w, h)) - .12) / .76, 0, 1)


def follow(prev, gray, point, motion):
    p = np.float32([[point]])
    opts = dict(winSize=(25, 25), maxLevel=3)
    q, valid, _ = cv.calcOpticalFlowPyrLK(prev, gray, p, None, **opts)
    back, ok, _ = cv.calcOpticalFlowPyrLK(gray, prev, q, None, **opts)
    x, y = q[0, 0]
    if valid.item() and 0 <= x < gray.shape[1] and 0 <= y < gray.shape[0]:
        if ok.item() and np.linalg.norm(back - p) <= 4:
            return (float(x), float(y)), "sparse"
        # The reverse patch can jump to a passing hand. Require the separate
        # dense inverse field to map the predicted location back to the seed.
        if np.linalg.norm(q + motion[int(y), int(x)] - p) <= 4:
            return (float(x), float(y)), "dense_checked"
    raise ValueError("Lost the selection point. Add a point guide on this frame")


def paint(layer, strokes):
    h, w = layer.shape
    for stroke in strokes:
        path = np.array([(min(w - 1, int(x*w)), min(h - 1, int(y*h)))
                         for x, y in stroke["points"]], dtype=np.int32)
        radius = stroke["radius"]
        value = 1 if stroke["keep"] else -1
        if len(path) > 1:
            cv.polylines(layer, [path], False, value, radius*2)
        for p in (path[0], path[-1]):
            cv.circle(layer, tuple(p), radius, value, -1)


class Tracker:
    def __init__(self, segment, strength):
        self.segment = segment
        self.strength = strength
        self.flow = cv.DISOpticalFlow_create(cv.DISOPTICAL_FLOW_PRESET_FAST)
        self.prev = None

    def step(self, rgb, guide):
        gray = cv.cvtColor(rgb, cv.COLOR_RGB2GRAY)
        h, w = gray.shape
        point = guide.get("point")
        overlap = None
        if point is not None:
            point = (min(w-1, int(point[0]*w)), min(h-1, int(point[1]*h)))
            corrections = np.zeros((h, w), np.float32)
            method = "guide"
            prior = None
        else:
            if self.prev is None:
                raise ValueError("Missing initial point")

            # Inverse flow samples the old mask at the current pixel's origin.
            motion = self.flow.calc(gray, self.prev, None)
            point, method = follow(self.prev, gray, self.point, motion)
            coords = np.indices(gray.shape, np.float32)[::-1].transpose(1, 2, 0) + motion
            prior = cv.remap(self.previous_mask, coords, None, cv.INTER_LINEAR)
            corrections = cv.remap(self.corrections, coords, None, cv.INTER_NEAREST)
        raw = self.segment(rgb, point)
        if raw[int(point[1]), int(point[0])] < .3 or (raw >= .5).sum() < 8:
            raise ValueError("No confident object at the prompt. Choose an interior point")
        if prior is not None:
            a, b = prior >= .5, raw >= .5
            overlap = float((a & b).sum() / (a | b).sum())
            if overlap < (.55 if method == "dense_checked" else .24):
                raise ValueError("Low mask overlap. Add a point guide on this frame")
            # Blend only agreeing regions and uncertain boundaries. Strong
            # disagreements must not leave a trail behind a moving subject.
            weight = self.strength * np.maximum(0, 1 - np.abs(raw - prior))
            raw = raw + (prior - raw) * weight
        paint(corrections, guide.get("strokes", []))
        alpha = raw.copy()
        alpha[corrections > 0] = 1
        alpha[corrections < 0] = 0
        self.point, self.prev = point, gray
        self.previous_mask, self.corrections = raw, corrections
        return np.rint(alpha * 255).astype(np.uint8), dict(
            point=[point[0]/w, point[1]/h], overlap=overlap,
            method=method, coverage=float(alpha.mean()), corrected=int(np.count_nonzero(corrections)))


def main():
    cv.setNumThreads(1)
    src, out = sys.stdin.buffer, sys.stdout.buffer
    args = json.loads(src.readline())
    tracker = Tracker(Segmenter(sys.argv[1]), args["stability"])
    w, h = args["width"], args["height"]
    out.write(b"ready\n")
    out.flush()
    for line in src:
        item = json.loads(line)
        n = item["w"] * item["h"] * 4
        buf = src.read(n)
        if len(buf) != n:
            raise ValueError("Incomplete source frame")
        rgba = np.frombuffer(buf, np.uint8).reshape(item["h"], item["w"], 4)
        rgba = cv.resize(rgba, (w, h), interpolation=cv.INTER_AREA)
        try:
            alpha, info = tracker.step(cv.cvtColor(rgba, cv.COLOR_RGBA2RGB), item["guide"])
        except ValueError as exc:
            out.write(json.dumps({"error": str(exc)}).encode() + b"\n")
            out.flush()
            return
        out.write(json.dumps(info, allow_nan=False).encode() + b"\n")
        out.write(alpha.tobytes())
        out.flush()


if __name__ == "__main__":
    main()
