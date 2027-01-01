"""Run with python3 scripts/test_person_matte.py. No trained weights required."""
import argparse
from fractions import Fraction
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import cv2 as cv
import numpy as np

import person_matte as matte


class PersonMatte(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def test_edges_and_inverse(self):
        mask = np.zeros((11, 11), np.float32)
        mask[3:8, 3:8] = 1
        for grow, pixels in [(-1, 9), (0, 25), (1, 45)]:
            self.assertEqual(np.count_nonzero(matte.alpha(mask, grow, 0, False)), pixels)
            fg = matte.alpha(mask, grow, 1, False)
            self.assertTrue(np.any((fg > 0) & (fg < 255)))
            np.testing.assert_array_equal(matte.alpha(mask, grow, 1, True), 255 - fg)
        mask[0, 0] = np.nan
        with self.assertRaises(ValueError):
            matte.alpha(mask, 0, 0, False)

    def test_portable_cadence_and_alpha(self):
        out = self.root / "alpha.webp"
        for fps in [Fraction(30), Fraction(60000, 1001)]:
            images = np.zeros((73, 8, 8, 4), np.uint8)
            images[:, :, :, 3] = np.arange(73)[:, None, None]
            matte.webp(out, images, 8, 8, fps, len(images))
            data = out.read_bytes()
            self.assertEqual(int.from_bytes(data[4:8], "little"), len(data) - 8)
            offset, start = 44, 0
            for i, original in enumerate(images):
                frame = data[offset:offset+24]
                self.assertEqual(frame[:4], b"ANMF")
                self.assertEqual(frame[23], 2)
                end = start + int.from_bytes(frame[20:23], "little")
                self.assertTrue(start <= i * 1000 / fps < end)
                start = end
                offset += 8 + int.from_bytes(frame[4:8], "little")
            self.assertEqual(offset, len(data))
            self.assertGreaterEqual(start, len(images) * 1000 / fps)
            if hasattr(cv, "imreadanimation"):
                ok, anim = cv.imreadanimation(str(out))
                self.assertTrue(ok)
                np.testing.assert_array_equal(anim.frames, images)
        with self.assertRaises(ValueError):
            matte.webp(out, [], 1920, 1080, fps, 30)

    def test_native_alpha_and_rate(self):
        out = self.root / "alpha.mov"
        images = np.zeros((5, 16, 16, 4), np.uint8)
        images[:, :, :8] = [3, 17, 199, 128]
        fps = Fraction(30000, 1001)
        matte.mov(out, images, 16, 16, fps)
        self.assertEqual(matte.probe(out), (16, 16, fps, 5))
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(out),
                                       "-pix_fmt", "bgra", "-f", "rawvideo", "-"])
        self.assertEqual(raw, images.tobytes())

    def test_batch_preserves_window_and_motion(self):
        args = argparse.Namespace(project=self.root / "p.json", source=self.root / "shot.mp4",
                                  output=self.root / "out.webp", track=3, clip="c", invert=False)
        clip = dict(id="c", asset="a", start=16000, duration=8000, source_in=8000,
                    track=1, x={"default": 77, "keys": []})
        project = dict(assets={"a": dict(kind="video", path="shot.mp4")}, clips=[clip])
        args.project.write_text(json.dumps(project))
        ops = matte.overlay(args, Fraction(30), 2)
        self.assertEqual(ops[0]["op"], "assert_clip_window")
        self.assertFalse(ops[1]["asset"]["has_audio"])
        self.assertEqual(ops[2]["clip"], dict(clip, id="c-person", asset="c-person", gain=0, track=3))
        with self.assertRaises(ValueError):
            matte.overlay(args, Fraction(30), 1)
        project["clips"].append(dict(clip, id="other", track=3))
        args.project.write_text(json.dumps(project))
        with self.assertRaises(ValueError):
            matte.overlay(args, Fraction(30), 2)


if __name__ == "__main__":
    unittest.main()
