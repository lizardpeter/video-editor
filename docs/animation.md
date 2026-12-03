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

## Temporal motion blur
Project-level `motion_blur` contains `samples` (1..16) and integer `shutter_angle` (0..360 degrees). Default 1 disables blur. The shared frame clock computes equally weighted subframe ticks centered on each nominal frame; edge samples clamp to the project boundary without dropping weights. Native and web render the entire composition at these times (including media, procedural sources, transforms and captions), then accumulate RGBA8 in a bounded integer buffer. Both preview and export use the same setting. Example transaction: `{"op":"set_motion_blur","settings":{"samples":8,"shutter_angle":180}}`. Costs up to N compositor passes and extra memory; enabled blur is limited to 16 Mi pixels (4096x4096 or equivalent). Accumulation is encoded SDR, not linear-light HDR. This is real temporal supersampling rather than a spatial smear. Browser video decoder and native FFmpeg may select different source frames around timestamps; pure procedural/animation timing is shared. The reference renderer rejects enabled motion blur.

## Non-destructive clip operations
`split_clip` takes an absolute project tick strictly inside a clip and a new ID. It preserves source time and all animation properties by shifting the right clip's existing keyframe time origin, not resampling curves. Inherited negative/out-of-range keyframes are intentionally retained to preserve cubic/spring/step interpolation at the cut. New interactive keys must be nonnegative; exact preset capture rejects tracks with inherited keys outside the clip bounds rather than approximating them. `duplicate_clip` takes a new ID, start and track and retains all source/curve/envelope settings. Both are atomic transactions available in desktop and browser inspectors. Browser undo/redo keeps bounded project snapshots (64 entries, 32 MiB per stack); relinking or opening a project clears history because external file permissions aren't historical snapshots. Desktop retains its existing undo/redo.

## Timeline interaction and project format
Shared `timeline::drag` generates validated ordinary move or trim-window operations, snapping to other clip edges, timeline boundaries, playhead or nearest rational-rate frame. Drag clips to move or their edges to shrink; Shift temporarily disables snapping. Trim-window preserves source phase, all curves (including inherited keys), and the original fade envelope. Extension is still via numeric inspector trim. `set_canvas` changes output width, height and rational FPS atomically without moving tick-based animation/audio; `set_duration` changes project bounds and rejects truncation of existing clips. Both editors expose project-format controls. The browser has pointer-drag/trim handles and native GUI uses the same Rust snapping logic. Browser and native UI interaction tests remain distinct; pointer smoke tests cover browser move and project format.

## Additional motion pack
`presets/motion.json` adds 24 exact power, circular, back and bounce easing variants, and 12 reusable motion recipes. They use the same Rust evaluation path as all other curves, in native and WebAssembly. Power exponent is constrained to 1–12; back overshoot to 0–6. Recipes are ordinary editable keyframes, not opaque effects. A loop-style preset is one cycle, not an implicit repeat.

## Studio motion: speed graphs, temporal influence and physical springs

For a broadcast/social motion-graphics style, use studio.fast-settle. The normalized time controls are (0.12,0,0.15,1), corresponding to outgoing influence 12%, incoming influence 85%, and zero endpoint velocity. It launches rapidly from rest and decelerates smoothly. Studio.ultra-settle exaggerates this; studio.sculpted and studio.symmetric give a sharper middle acceleration with long anticipation/settling. These are authored house curves, not measured creator-specific curves.

Temporal Bézier stores outgoing/incoming influence as fractions (0.001–1) and endpoint velocities normalized to displacement per segment duration (-16 to 16). Conversion: x1=outgoing influence, y1=x1*outgoing velocity, x2=1-incoming influence, y2=1-incoming influence*incoming velocity. For a scalar displacement D over seconds T, normalized velocity v corresponds to D*v/T property units per second. This represents scalar temporal handles, not spatial path tangents. A speed graph displays signed interval-average velocity; discontinuities are visible as finite bin spikes, not falsely continuous derivatives.

DampedSpring solves the classical unit-mass oscillator from rest, with damping ratio 0.05–2 and natural cycles 0.25–8 over the segment. Under-, critical and over-damped branches are supported. A quintic residual taper over the last quarter gives an exact settled endpoint and continuous velocity. This deliberate finishing taper is not a completely unconstrained physical simulation. All values are stateless, deterministic and serializable.

References: Adobe After Effects speed/keyframe influence https://helpx.adobe.com/after-effects/desktop/animate-in-after-effects/speed-between-keyframes/speed.html ; GSAP easing families https://gsap.com/docs/v3/Eases/ ; Apple WWDC23 spring design https://developer.apple.com/videos/play/wwdc2023/10158/ .

Native and browser curve editors now display a value/progress graph or normalized signed speed graph and allow direct editing of influence, endpoint velocities, damping ratio and natural cycles. Select a studio curve then use Edit selected curve parameters to copy the named definition into editable fields; the named preset is not modified. Peak speed and halfway completion are displayed. Browser users can save edited definitions as reusable JSON packs; native users can write compatible pack files or capture clip keyframes.

## Independent motion layers

The default preset application in native and web editors now creates an independent animation layer rather than replacing a property's base keyframes. Layers have ID, name, enable state, weight (0..1), a clip-local time window and explicit hold-before/hold-after flags (both off by default). Each track uses additive offsets, multiplicative factors or absolute overrides. Canvas-relative position converts to pixel offsets when the recipe is applied. Evaluate the base curve first and then each property layer in insertion order. Relative offsets add, factors multiply, and absolute values interpolate from the prior result using layer weight. Non-active layers pass through unchanged; discontinuities are possible if a non-neutral endpoint is not held. Separate clip entrances, exits, emphasis, camera movements and audio layers can overlap without destroying base keys. Source media is untouched.

Each layer's actual keys and easing are serialized, not a reference to an external preset. Trim/split shifts all time domains exactly, preserving inherited keys; duplicate clones the layer stack. Retime scales all key times (integer rounding) and rejects key collisions or windows outside the current clip. Controls are atomic and respect track locking. The property inspector edits the base while the compositor, actual value graph and audio mixer sample the composed result. Capturing a flat keyframe preset from layered animation is rejected explicitly, not approximated.

```sh
video-editor preset-apply project.json clip-1 studio.title-rise --layer entrance --length 144000
video-editor preset-apply project.json clip-1 motion.cinematic-drift --layer camera --length 480000 --weight 0.6
video-editor motion-layers project.json clip-1
```

Agent operations: add_motion_layer (with typed tracks), set_motion_layer (settings), retime_motion_layer (start/end), remove_motion_layer. Layers are supported by the native-media and WASM engines; the legacy FFmpeg reference renderer rejects them. At most 32 layers per scalar curve and 64 groups per clip.

Layer precedence is explicit and shared across properties. Reorder via `reorder_motion_layers` with a permutation of group IDs; earlier layers evaluate first. `set_motion_layer_track` replaces one track's blend operation and ordinary editable keys while retaining group bounds and metadata. Interior keys may be added/removed, easing changed and values adjusted; move or resize the whole group with retime. The editor displays a clip-relative bar and per-track keyframe controls. The graph shows composed output in blue and the editable base in amber.

## Reusable motion stacks

A version-1 preset pack can also contain a `stacks` map. Each stack has a name, category, duration_ms and ordered layers. Every layer has a normalized `at` and `end` window, ordinary layer settings, and reusable property tracks. The whole stack appends in one atomic edit transaction. Captured stacks retain edited keys, weights, enable flags, endpoint hold flags and precedence, without flattening. Position offsets and absolute positions are normalized to the source canvas; scale multipliers and other values retain their units. When applied to a new duration, normalized times round to integer ticks; a collapsed window or key collision rejects the transaction. Capture deliberately does not copy base keyframes or media and rejects inherited layer windows outside the clip. The desktop and browser inspectors apply a stack at the clip start, playhead, or end, or fit it to a full clip. Both can save their motion layers as portable JSON. Four bundled stack examples cover titles, cards, logos and audio.

```sh
video-editor stack-apply project.json clip-1 studio.title-sequence my-title --length 480000
video-editor stack-capture project.json clip-1 custom.my-title "My title sequence" presets/my-title.json
```

## Title graphics

Text titles are generated image assets, not rasterized screenshots or baked video. The shared Rust engine shapes lines with Rustybuzz and rasterizes their actual font bytes, selected by SHA-256. Font size, tracking, line height, alignment, fill, outline and shadow are editable. Character-cluster, word, line and typewriter reveals use source-relative ticks, independently from clip motion layers. Reveal animation respects seeking, source in-points, splitting and export. Native and browser rendering cache glyphs and reuse the fully settled image; seeks into an active reveal bypass the settled-frame cache. The source monitor and title preview use the same rasterizer. Title edits affect all clips sharing the asset. Missing glyphs or insufficient title dimensions report errors; font fallback and comprehensive mixed-direction layout are not implemented yet.

Opt-in `wrap_words: true` measures candidate lines using the selected font's shaped glyph advances, actual glyph extents and tracking, with padding and outline/shadow margins reserved. It wraps at ordinary spaces, preserves explicit line breaks and non-breaking spaces, and rejects overlong words or more than 32 resulting lines. It does not shrink text or silently clip it. Wrapping is shared by native and WASM renderers and exposed as **Wrap words to canvas** in both title editors. Existing projects default to `false` for exact compatibility.

### Grouped affine title reveals
The optional reveal fields are `order` (forward, reverse, center_out, outside_in), `offset_x` and `offset_y` (source pixels, -512..512), `start_scale` (0.1..2), `start_rotation` (clockwise degrees, -180..180) and `fade` (default true). The selected easing drives the active unit from the starting transform to identity; spring overshoot is supported with a positive bounded scale. Before its stagger delay a unit is invisible, even with fading disabled. At the exact end it is fully opaque at its original position. Typewriter uses the same order but reveals units instantly, without affine motion.

Pivots are the visible bounding-box centers of entire shaped clusters, words or lines, so combining marks and ligatures stay grouped. Fill and outline are inverse-mapped with bilinear coverage; shadow follows the transformed mask at its configured fixed source offset. Transformed glyphs can be clipped by the title source canvas; allow sufficient padding. Legacy vertical-only motion retains integer translation and settled frames use the original pixel path. Effects are evaluated in the shared CPU title generator, not on a dedicated GPU glyph shader. Compositing can still use the GPU.

Example title reveal (source-local duration 0.75 s):

```json
{"mode":"character","order":"center_out","delay_ticks":0,"duration_ticks":180000,"stagger":0.55,"offset_x":-24,"offset_y":36,"start_scale":0.65,"start_rotation":-15,"fade":true,"easing":{"type":"temporal_bezier","outgoing_influence":0.12,"incoming_influence":0.85,"outgoing_velocity":0,"incoming_velocity":0}}
```

Both title editors expose these fields. The studio-motion example demonstrates three different stagger orders and composes title-level transforms with independent clip animation layers. Full per-glyph arbitrary keyframe curves and bidirectional text layout remain future work.
