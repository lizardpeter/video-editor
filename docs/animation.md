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

## Modular presets
`presets/core.json` supplies 21 named easing choices and 25 multi-track recipes. Packs use version 1 and contain named `easings` and `animations` maps. Keys span normalized time 0..1 and refer to named easing IDs or inline easing objects. Tracks use absolute values, add/multiply relative to the original property at the start, or canvas fractions for X/Y. A preset window is clip-local, and endpoints hold before/after the window. Applying compiles to ordinary SetCurve transactions; no preset dependency at render time. Existing animated properties require explicit replacement. Non-targeted properties are untouched. Native builds discover JSON files recursively in the executable's presets folder on library query; repository packs are embedded at build time for all platforms. Conflicting IDs fail, identical copies deduplicate. Add your own JSON pack, no renderer code or installation needed. Cross-pack named references must resolve when the pack is merged (put related definitions in one pack). Browser import is explicit file access. CLI: `video-editor preset-list`, `video-editor preset-validate custom.json`, `video-editor preset-apply project.json clip-1 pop-in --length 120000`. Use `--replace` to overwrite existing keys on affected properties. Full transform hierarchy and arbitrary effect parameter animation remain future work.

The browser animation panel offers a searchable-by-category select, timing, placement and explicit overwrite controls, and a real easing graph sampled by WASM. Select an easing, edit custom Bézier handles numerically or drag them on the graph, then set a keyframe at the playhead. Save an easing or capture existing clip keyframes as a JSON pack; the browser remembers imported/custom presets locally (subject to browser storage) and exports a portable file. Captured X/Y tracks use `canvas_absolute` to preserve proportional positioning across resolutions; other values are absolute. Native GUI has the same catalog, easing graph, numeric custom Bézier control and keyframe operations. Native custom packs can be added directly under `presets/` and refreshed, or captured using `video-editor preset-capture project.json clip-1 custom.my-move "My move" presets/my-move.json` (will not overwrite). Capture uses the full clip duration and rejects keys outside the clip. Existing keys are never overwritten by a preset unless explicitly enabled.

## Animated color grades
The shared property registry now includes exposure (stops, -4..4), brightness (-1..1), contrast and saturation (0..3), warmth and tint (-1..1). These are ordinary curves, compatible with presets, capture, keyframes, CLI and both inspectors. Neutral defaults preserve older projects. The grade evaluates into a 3x4 signed fixed-point affine RGB matrix once per layer/frame; CPU, Vulkan/Metal/DX12 and WebGPU use matching integer math before alpha compositing. This first grade operates on encoded SDR RGB (not HDR or scene-linear color management); alpha is unchanged. Six reusable color-animation presets are included. Legacy FFmpeg reference rendering rejects non-neutral grades rather than silently dropping them. The browser property selector is generated from the Rust property registry.

## Compositing blend modes
Each clip has a named `blend` setting: normal (default), multiply, screen, overlay, add, difference, darken, lighten. Select it in either inspector, or apply `{"op":"set_blend","id":"clip-1","blend":"screen"}`. Modes run on graded source RGB against the accumulated opaque backdrop, then source alpha and opacity are applied. Integer channel formulas match CPU and WGSL; this is SDR compositing, not HDR linear-light blending. Modes are discrete clip settings, not curves; animating a blend mode's strength is not yet supported separately from layer opacity. The legacy FFmpeg path rejects non-normal blends.

## Smooth rasterization and masks
Bilinear filtering is now the default; nearest remains selectable for pixel art. Fractional translations are quantized to 1/256 pixel and carried into the inverse rotation. The shared CPU/WGSL filters interpolate premultiplied alpha (preventing hidden transparent colors from bleeding into edges) and use fixed-point texture coordinates. Rotation/scale bounding boxes still use integer sizes; no mipmap or anisotropic filter yet. Per-clip rectangle or ellipse masks use normalized coordinates with animatable left/top/right/bottom/feather curves; feather is an inward ramp in normalized coordinates (ellipse uses a squared-radius approximation). Invert is a discrete clip option. Four directional reveal presets use these properties. The legacy FFmpeg reference backend rejects non-neutral masks; native and WASM support them. UI property metadata includes a nested path for the mask curves.

Volume and stereo balance curves are registered in the same shared property system. Unlike visual properties they are evaluated on the 48 kHz sample clock. Audio presets can combine multiple automation tracks and be captured/exported exactly like visual presets.
