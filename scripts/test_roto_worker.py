"""Synthetic tests for the CPU tracker. No weights or footage required."""
import unittest
from unittest.mock import patch

import cv2 as cv
import numpy as np

from roto_worker import Tracker, follow


class TrackingTests(unittest.TestCase):
    def setUp(self):
        cv.setNumThreads(1)
        self.rgb = np.random.default_rng(7).integers(0, 255, (128, 128, 3), dtype=np.uint8)
        self.raw = np.zeros((128, 128), np.float32)
        self.raw[20:108, 30:92] = 1
        self.tracker = Tracker(lambda rgb, point: self.raw, .35)

    def test_strokes_move_with_subject_and_reseed_clears_them(self):
        initial = dict(point=[.5, .5], strokes=[
            dict(keep=False, radius=3, points=[[.375, .5], [.375, .625]]),
            dict(keep=True, radius=2, points=[[.75, .5]])])
        alpha, _ = self.tracker.step(self.rgb, initial)
        self.assertEqual(alpha[72, 48], 0)
        self.assertEqual(alpha[64, 96], 255)
        self.raw = np.roll(self.raw, 6, axis=1)
        moved = np.roll(self.rgb, 6, axis=1)
        alpha, info = self.tracker.step(moved, {})
        self.assertGreater(info["overlap"], .93)
        self.assertEqual(alpha[72, 54], 0)
        self.assertEqual(alpha[72, 48], 255)
        self.assertEqual(alpha[64, 102], 255)
        alpha, info = self.tracker.step(moved, dict(point=[.5, .5]))
        self.assertEqual(info["corrected"], 0)
        self.assertEqual(alpha[72, 54], 255)

    def test_rejects_identity_jump_and_empty_selection(self):
        self.tracker.step(self.rgb, dict(point=[.5, .5]))
        self.raw = np.zeros_like(self.raw)
        self.raw[58:70, 58:70] = 1
        with self.assertRaisesRegex(ValueError, "overlap"):
            self.tracker.step(self.rgb, {})
        self.raw.fill(0)
        with self.assertRaisesRegex(ValueError, "confident"):
            self.tracker.step(self.rgb, dict(point=[.5, .5]))

    def test_reverse_patch_failure_requires_dense_confirmation(self):
        gray = self.rgb[:, :, 0].copy()
        motion = np.zeros((128, 128, 2), np.float32)
        def track(x):
            return np.float32([[[x, 64]]]), np.uint8([[1]]), None
        with patch.object(cv, "calcOpticalFlowPyrLK", side_effect=[track(70), track(24)]*2):
            with self.assertRaisesRegex(ValueError, "Lost"):
                follow(gray, gray, (64, 64), motion)
            motion[64, 70] = [-6, 0]
            _, method = follow(gray, gray, (64, 64), motion)
            self.assertEqual(method, "dense_checked")


if __name__ == "__main__":
    unittest.main()
