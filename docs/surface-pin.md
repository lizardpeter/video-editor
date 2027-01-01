# Perspective corner pin

Use a single moving clip to fill a screen, sign or flat face of a 3D object. As the camera approaches the surface, expand its four corners to the canvas edges. The same clip continues playing through the move, including its source offset and audio.

## Try it

Open [the self-contained example](../examples/surface-pin.json) in the browser editor or a desktop build with `native-media`. Scrub the first 1.6 seconds and select the upper clip, `panel`. The checkerboard and background are generated in the project. No downloads or relinking are needed.

1. Put the incoming shot above the background. Select it and open **Perspective • Corner pin** in the inspector.
2. **Fly to full frame** makes a quick eased move with up to 17 ordinary keys. It starts at the clip's first frame and lands after one second or halfway through a short clip, whichever comes first. For a custom path, start with **Pin to four corners**.
3. Scrub to a moment in the move. Drag the handles in the browser diagram or enter each corner's X and Y percentages in either inspector. A change saves a key at the playhead. **Add key** preserves the current shape.
4. **Fill frame** sets all four corners at the playhead. Remove any later keys if the clip should stay there. **Delete key** removes a single key and **Remove corner pin** clears the whole effect.

The entire source maps to the four corners. Prepare a crop first if the source aspect ratio differs from the surface. Match the camera's projected corners at each frame for exact perspective. The editor works with flat surfaces and supplied positions. Use a separate foreground layer for objects that should obscure the mapped video.

## Automate the move

Pass an array to `video-editor check-edits project.json edits.json`. Apply the checked batch with `video-editor apply project.json edits.json --expect-revision <revision>`.

```json
[{"op":"fly_to_full_frame","id":"panel"}]
```

The preset refuses to overwrite existing keys. Use `set_surface` to specify or replace the entire path. This example starts in perspective and reaches the canvas edges at one second.

```json
[
  {
    "op": "set_surface",
    "id": "panel",
    "surface": {
      "keys": [
        {"tick": 0, "corners": [[0.16,0.14],[0.55,0.26],[0.55,0.74],[0.16,0.86]]},
        {"tick": 240000, "corners": [[0,0],[1,0],[1,1],[0,1]]}
      ]
    }
  }
]
```

Use `[{"op":"set_surface","id":"panel","surface":null}]` to remove the effect.

- Times are clip-local ticks at 240,000 per second. Trims and splits shift the keys to preserve the animation. Keys outside the visible interval may still affect interpolation.
- Corner order is top left, top right, bottom right, bottom left. The canvas runs from (0, 0) to (1, 1), with Y increasing downward. The inspector shows percentages. JSON uses fractions. Coordinates from −8 to 9 allow movement outside the frame.
- Each axis interpolates linearly. The first and last shapes hold beyond their keys. Use up to 16,384 keys in strictly increasing order. The quadrilateral must stay clockwise and convex throughout the move. A fold between two valid keys also rejects the batch.
- Pinning applies to visual layers. It runs before the ordinary clip transform, mask, color and opacity. Leave the transform at its defaults for a full-frame landing. The shared Rust sampler uses an inverse perspective transform and skips resampling at full frame when dimensions match.
- The browser and native media renderer support pins on canvases up to 16,777,216 pixels. The projection runs on the CPU, even with GPU compositing. The legacy FFmpeg command renderer reports an error for pinned projects.
- Applying the first pin selects project version 2 so older editors reject the file instead of dropping the effect. Removing the final pin returns it to version 1.

## Regression checks

```sh
cargo test --lib surface::tests
# After building the web editor and serving the repository root on port 8080
cd web
node surface-smoke.mjs
```

The browser test opens the example, compares pixels across seeks and output sizes, drags a corner, edits a coordinate, fills the frame and undoes the change.
