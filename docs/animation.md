# Animation and distributed rendering

Keyframes are measured in local clip ticks (240000 ticks/second). The outgoing easing belongs to the left key. Native compositor samples exact timeline time, independent of rendering speed or seek order. Supported properties: x, y, scale_x, scale_y, opacity. Scale is relative to fit-to-canvas with center anchoring. Negative scale and opacity are clamped. CSS named ease/ease_in/ease_out/ease_in_out, cubic_bezier, linear, hold, steps and spring are available in native rendering. Steps support count and jump_start. The temporary reference FFmpeg backend does not support all easing or transform types.

Example agent transaction:
```json
[
  {"op":"set_keyframe","id":"clip-1","property":"opacity","key":{"tick":0,"value":0,"easing":{"type":"ease_out"}}},
  {"op":"set_keyframe","id":"clip-1","property":"opacity","key":{"tick":120000,"value":1}},
  {"op":"set_keyframe","id":"clip-1","property":"scale_x","key":{"tick":0,"value":0.8,"easing":{"type":"spring","damping":6,"frequency":10}}},
  {"op":"set_keyframe","id":"clip-1","property":"scale_x","key":{"tick":120000,"value":1}}
]
```

Keys are inserted in order, replaced at equal ticks, removed by exact tick. Batch failures roll back all edits. Render frame ranges with a native build:
```sh
video-editor render-frames project.json frames-0 --start 0 --end 120 --acceleration auto
video-editor render-frames project.json frames-1 --start 120 --end 240 --acceleration auto
```
End is exclusive. Each new output directory contains globally numbered PNGs and a completion manifest including hash of concatenated raw RGBA frames, dimensions, frame rate, backend, range. Partial failed outputs lack a manifest; use a fresh destination for retries. CPU mode is useful for reproducible runner tests. Distributed assembly and audio muxing are not yet automated.

Clips also support animated `rotation` in degrees, clockwise about the rectangle center. Rotation is sampled on the same keyframe clock and quantized into fixed-point coefficients shared by the CPU and GPU shader. Existing projects default to zero rotation. The reference FFmpeg renderer rejects rotated clips; native-media and browser rendering support them.

Custom clip anchor coordinates are normalized to [0,1], with (0.5,0.5) retaining existing center behavior and (0,0) selecting the upper-left corner. The anchor stays at its original fitted rectangle location plus position offsets while scaling and rotation change. The shared frame planner converts it to a shifted rectangle with integer pixel rounding, so native and browser use the same compositor. Set with `{"op":"set_anchor","id":"clip-1","x":0,"y":0}`. Native and WASM support custom anchors; the legacy reference renderer rejects them. Full parent/child transform hierarchies are not yet implemented.
