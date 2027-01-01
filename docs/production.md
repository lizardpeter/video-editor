# Short-form production

The browser and native editor share the project clock (240,000 ticks per second), markers, motion layers and source effects. Use a native-media build with the packaged FFmpeg tools for the commands below. Keep projects and caches private when working with private footage.

## Start with a reference

```sh
video-editor study reference.mp4 > report.json
video-editor reconstruct reference.mp4 cut.json --threshold 32 > analysis.json
video-editor draft cut.json first.mp4 --edge 360
video-editor draft cut.json join.png --frame 83
```

Study reads presentation timestamps and compares 96 × 54 luminance frames. It reports possible cuts, sparse translation and zoom, picture timing relative to sound, repeated frames, irregular intervals and near-black frames. It withholds beat offsets if the audio clock appears unreliable. Limit each input to 900 seconds and 60,000 frames. Lower the threshold for subtler cuts. Flashes and camera motion can trigger false cuts.

Reconstruct produces editable muted picture shots with source offsets and a continuous soundtrack on a hidden picture track when audio exists. It skips cuts less than two output frames apart and uses the average source rate (30 fps fallback). Review variable-rate sources and rotation. Titles, transitions and grades already baked into the picture remain baked in. Use `study --edits cuts.json` to get only the marker transaction.

Draft uses short-GOP proxy media where eligible, falls back to originals and keeps completed previews in a sibling .render-cache directory. Use `--cache DIR` to reuse across projects. The cache includes sensitive media and does not evict itself. Hashing and creating proxies costs time on first use. Always do the final render with originals. GPU compositing is optional on supported builds. Source effects currently use CPU or WebAssembly.

## Time a new edit

```sh
video-editor rhythm cut.json --kind bass --every 2 --edits cues.json
video-editor check-edits cut.json cues.json
video-editor apply cut.json cues.json --expect-revision REVISION_FROM_CHECK
video-editor montage cut.json proposed.json --shots shot-001,shot-002 --track 4
```

Replace example IDs and use a fresh revision from each check. Review the batch before applying. Rhythm merges markers unless given `--replace`. Choose all, bass, drops, beats or words. Audio cues are estimates from three frequency bands at 10 ms intervals. Word starts require timed caption words. No vocal stem separation is performed. In the browser use the rhythm inspector to measure the mix, seek on its waveform, edit markers, animate hits and cut shots. Select enough footage to cover each interval. Montage uses adjacent marker pairs and leaves the original tracks in place.

For staggered bottom, top and middle masks ending in a full middle shot, start with three sufficiently long visual clips and three empty tracks. The first three ticks are reveal endpoints. The last ends the expansion. Each new clip starts with a fresh transform.

```sh
video-editor panels cut.json layout.json --shots a,b,c --track 5 --ticks 48000,150000,270000,390000
video-editor match-sound cut.json music master.wav --search-ms 3000 --edits swap.json
```

Match sound requires a separate audio asset and unlocked, unlinked clips. It checks waveform alignment across multiple windows before proposing relinking and source offsets. A different mix, heavy compression, stretch or inadequate source handles can prevent a match.

## Refine individual shots and cuts

Use the Shot inspector on the outgoing clip to preview, adjust or clear a transition. The next shot must touch it on the same track. Each side uses its own existing frames. The effect builds into the cut and decays on the next shot. Neither source timing nor the soundtrack moves. Keep the effect windows short enough to avoid overlap. Five frames per side at 30 fps equals 40,000 ticks per side.

```json
[
  {"op":"replace_shot","id":"shot-002","asset":"alternative","source_in":0},
  {"op":"cut_transition","left":"shot-001","right":"shot-002","style":"whip_left","ticks":40000,"strength":0.55}
]
```

Replace picture changes one clip, preserving its placement, animation and effects. Import the alternate source first. Use a muted picture clip with enough replacement footage and keep sound separate. Locked clips, linked captions and invalid speed ramps can block the change. Clear a transition with the same IDs and a null style. Use a current reader for projects containing paired effects.

### Suggest transitions from movement and sound

```sh
video-editor suggest-cuts edit.json full-draft.mp4 proposed.json --track 0 --frames 5 --strength 0.42 > decisions.json
video-editor check-edits edit.json proposed.json
video-editor apply edit.json proposed.json --expect-revision REVISION_FROM_CHECK
```

Render the full current timeline at project frame rate before suggesting cuts. Review decisions and the proposed batch before applying. Matching frame count and rate cannot prove that a draft is current. The tool estimates movement separately on both sides, looks for a nearby cue in the project mix and limits repeated moves. Adjust the cue window with `--tolerance-ms` and minimum separation with `--spacing-ms`. Subject motion can resemble a pan. Check the result in motion with sound. It is fine to keep a straight cut.

## Track a subject

In the browser select a picture clip and pause on a frame with a clear view. Open **Track • Subject & mask**, click **Load frame** and drag a box around a distinctive detail. Set the number of frames and output, then **Track forward**. Inspect the path, use **View last match** and check where the tracker stopped before **Apply track**. Cancel leaves the timeline unchanged. Undo removes the whole transaction.

- A spotlight or opaque rectangle creates a separate generated matte with four editable mask curves. Delete the matte clip to remove the effect. Verify every frame before relying on a cover for privacy.
- To follow with a title, sticker or other unpinned picture, position it on a higher track at the first frame. Choose it under Result. The new layer adds the tracked displacement to the overlay's own animation only during the matched interval. Trim the overlay to that interval if it should disappear afterward. Keep it clear of the detail during analysis.

Try the portable moving target in [examples/follow.json](../examples/follow.json). In the browser select the dot at frame zero, draw a box around it and track 60 frames. For an automated pass use a new output directory.

```sh
video-editor render examples/follow.json dot.mp4 --acceleration cpu
video-editor track-subject examples/follow.json dot.mp4 matte.json --source dot --first 0 --frames 60 --rect 0.12,0.35,0.16,0.30 --track 2 --id light > path.json
video-editor check-edits examples/follow.json matte.json
```

Use a current full-length render with matching cadence, framing and frame count. A matching clock alone cannot verify content. The rectangle uses normalized canvas left, top, width and height. First is an absolute zero-based frame. Stay within a single visible source shot for 2–600 frames. Use an empty track above it, add `--cover` for a rectangle or replace `--track 2` with `--attach overlay-id`. Check the path and apply to a copy using the checked revision. A partial result ends before the first unmatched frame. Start another pass there if needed.

### Recover a subject and guide scale

The shared Rust tracker compares the previous and original patches in brightness or color on a 320-pixel long edge. For a strong isolated color it follows the centroid, keeping the box offset separate from the search window. It measures translation. Repetitive textures, rotation, cuts, occlusion and rapid motion can still fool it. Browser analysis uses composited frames. Compression and resizing can change draft matches.

- **Retry frames** defaults to zero. Choose 1–12 to look for a strong match after a short loss. The tracker predicts from the last velocity. A successful match closes the gap with a straight line. An unresolved tail ends at the last match. Amber segments mark estimated positions. Opaque covers reject gaps.
- To correct drift, enter a later absolute frame under **Inspect frame** and click **Inspect**. Drag a new box to save a correction. Repeat for other frames and click **Track forward** again. Click **Remove** with a frame number to delete a correction. **Return to start** exits inspection without adding a box. **Load frame** clears the pass.
- Each correction starts a fresh search from that frame, even after a stop. It can bridge a longer gap than the retry limit. Check every estimated frame. Add a guide before an abrupt change if you need a steady size until then. Width and height interpolate independently between boxes and hold after the last one. Attached overlays multiply their own scale by those ratios. Keep the same aspect ratio for uniform zoom. The tracker does not estimate depth or outline a subject.

Try [the recovery example](../examples/recovery.json). It hides a growing target on frames 24–26. Frame 45 provides a new size. Save the following as guides.json. Use a strictly increasing list inside the requested range, excluding the initial frame.

```json
[{"frame":45,"rect":[0.553,0.15,0.21,0.4]}]
```

```sh
video-editor render examples/recovery.json recovery.mp4 --acceleration cpu
video-editor track-subject examples/recovery.json recovery.mp4 move.json --source dot --first 0 --frames 60 --rect 0.12,0.35,0.16,0.30 --track 2 --id light --recover 3 --guides guides.json > report.json
video-editor check-edits examples/recovery.json move.json
```

In this example expect 57 tracked and 60 covered frames. The report counts explicit guide frames as tracked. Inspect path.interpolated for estimated frames (score zero), path.recovered for automatic restarts, path.guides for explicit boxes including the initial one and path.sizes for output dimensions. first_unmatched identifies the start of any unresolved tail. Keep the report alongside the editable project to reproduce the pass.

## Motion-interpolated speed ramps

For a portable, rendered speed change, the native Studio CLI can create a new silent MP4 and a checked picture replacement. The ordinary Set speed ramp control remains available for quick timing edits. Start with a single uncut progressive shot, reset any existing ramp and mute its source sound. Keep music on its own track. Choose new output paths. The MP4 goes beside the project.

```sh
video-editor smooth-ramp edit.json take-fast.mp4 swap.json --source shot-001 --bias 0.49 --factor 4 > timing.json
video-editor check-edits edit.json swap.json
```

Review the movie, then apply swap.json to a copy with the checked revision. The shot stays the same length. All other clips keep their sources. Retiming a picture changes where the subject is at a given instant, so rerun tracking for any synchronized overlays.

- Positive bias starts slower and accelerates. Negative bias starts faster. The range is −0.95 through 0.95, excluding zero. The curve spans the first and last displayed pictures. The report lists the selected intermediate sample index for each output frame. Divide by the factor for its position in source frames relative to the shot.
- The bundled FFmpeg motion estimator sees only the trimmed source window. Its extra lookahead comes from the last picture and ends beyond the selected range. Check fast turns, hair, limbs, flashes and lettering for artifacts. To replace individual estimates with the nearest real source pictures, render again with new paths and e.g. `--snap 2,3` for the third and fourth output frames. If two times would coincide the command rejects that choice. Distinct times cannot guarantee distinct pictures in the source.
- Use 3–600 frame-aligned pictures at the timeline cadence with zero-based source timestamps. The factor is 2–8 and the intermediate rate must be at most 480 fps. Use even-sized SDR yuv420p sources with each dimension between 32 and 4096. The command checks the source hash, output count and timestamps before publishing the file. The MP4 uses H.264 and is re-encoded.

## Motion and compositing

Example edit batch for a muted video clip. The speed change holds both endpoints and preserves clip duration. Set bias to null to reset. Add effects and edit intensity curves in the browser inspector. The project upgrades to version 3 for effects and ramps. Keep a backup for older players.

```json
[
  {"op":"add_effect","id":"shot-001","kind":"prism"},
  {"op":"set_ramp","id":"shot-001","bias":0.45},
  {"op":"accent_markers","id":"shot-001","effect":"punch","strength":0.8,"layer_id":"hit-01"}
]
```

Accents require markers in the chosen clip. Choices include punch, flash, shake and spin. Use `set_effects` with an ordered array of kind, amount curve and optional phase. Effects include ripple, prism, push (zoom blur), key_green, sparks and extrude (simulated depth). Use [corner pins](surface-pin.md) for perspective and [animation layers](animation.md) for independent motion.

### Cloud CPU object tracking

The native-media CLI uses the export decoder, an embedded Python worker and the same MagicTouch float32 v1 weights as the web tool. It runs without a browser, GPU or inference service. For Linux x86-64, install the optional worker dependencies once. A staged web/roto-runtime/magic_touch.tflite also works. The worker verifies the model SHA-256 at startup.

```sh
python3.12 -m venv .venv-roto
.venv-roto/bin/python -m pip install -r scripts/roto-requirements.txt
.venv-roto/bin/python -B scripts/test_roto_worker.py
curl -fL https://storage.googleapis.com/mediapipe-models/interactive_segmenter/magic_touch/float32/1/magic_touch.tflite -o magic_touch.tflite
```

Choose a point inside the moving subject in **uncropped source coordinates**. Both axes run from 0 inclusive to 1 exclusive, starting at the top left. This example assumes a clip called `shot` covering frames 0 through 29 and a title between the source track and an empty track 3.

```sh
video-editor rotoscope project.json mask-edits.json \
  --python .venv-roto/bin/python --model magic_touch.tflite \
  --source shot --first 0 --frames 30 --point 0.48,0.35 \
  --track 3 --id foreground > mask-report.json
video-editor check-edits project.json mask-edits.json
rev=$(python3 -c 'import json; print(json.load(open("mask-report.json"))["revision"])')
video-editor apply project.json mask-edits.json --expect-revision "$rev"
```

- With `--track` and `--id`, the silent copy occupies the original clip window and is transparent outside the tracked frames. Omit both to mask the original and leave its other frames visible. Add `--invert` to keep the background instead. Inversion creates transparency. It cannot reconstruct missing scenery.
- `--first` is a zero-based timeline frame included in the count. Add `--backward` to run toward earlier frames. Use an unlocked, unmasked file video. A run covers 1–300 frames on one shot. Split longer shots first. The matte preserves aspect ratio up to 512 pixels on the long side, with a minimum of 32 on the short side. The encoded limit is 16 MiB per clip.
- Add `--guides corrections.json` for corrections. Each frame can have one entry. Brush radius is in matte pixels (1–64). Paint applies after segmentation and travels with the optical flow. A new point on a later step clears prior corrections and resets tracking. Supply the initial point on the command line.

```json
[
  {"frame":0,"strokes":[{"keep":false,"radius":9,"points":[[0.68,0.42],[0.69,0.44]]}]},
  {"frame":16,"point":[0.54,0.39],"strokes":[{"keep":true,"radius":4,"points":[[0.57,0.41]]}]}
]
```

The tracker segments each frame. Sparse forward/backward optical flow checks point motion. If the reverse patch fails, dense inverse motion and a stricter mask overlap test must agree. The report identifies these frames with `dense_checked`. Overlap compares a new prediction with the previous prediction warped into this frame, before brush corrections. It measures continuity, not accuracy. Review low overlap, sudden coverage changes, thin features and occlusions visually. Set `--stability` from 0 to 1 to control how much nearby prior coverage influences uncertain edges (default 0.35).

On a lost point or low overlap, add a new point at the reported frame and rerun. Failed tracking writes no edit batch. Successful runs refuse to overwrite an existing batch. Keep the original media unchanged through apply. The revision guard checks the project file, and the report records the source SHA-256 separately. Applied masks are editable in the web inspector and render without Python or the model.

### Paint a source mask

In the desktop app or the web workspace select a picture clip and put the playhead inside it. Choose **Inspector → Clip → Paint mask**. Paint or erase coverage on the original source. Adjust radius and softness, use **Undo stroke** to back up, or press Escape to discard the draft. Existing masks open with their saved coverage.

**This frame** replaces only the selected source interval. **Entire clip** replaces the mask across the clip with one static drawing. **New foreground layer** creates a silent copy above the original with space for text in between. Turn it off to edit the selected clip. Choose **Apply mask** and save the project. Undo and redo operate on the entire applied change.

Use **Space** for playback, the left and right arrows for frame stepping, **B** to split and **Delete** to remove a selected clip. Use Ctrl or Command with S to save, Z to undo and Shift+Z to redo.

### Rotoscope an object

For browser model tracking choose **More tools**, relink local media if needed, then select a visual clip and open **Inspector → Rotoscope • Object mask → Open rotoscope**. The canvas shows the source before grading, effects, transforms or titles.

1. Choose **Select** and click a distinctive part of the object. Inspect the green overlay, isolated cutout or black and white matte. A new selection replaces the mask on that frame.
2. Use **Paint in** and **Paint out** to fix the outline. **Undo stroke** reverses a change on the current frame. Set **Steps**, then track forward or backward. The tracker follows the clicked detail and brush strokes with local RGB patch matching. MediaPipe MagicTouch estimates a fresh silhouette each frame. Inspect fast hands, occlusions and nearby similar objects. Low overlap stops the pass before accepting a suspect frame. **Stop** keeps completed frames in the dialog.
3. Step through frames to review. Brush edits on a reviewed frame affect that frame alone. To propagate a new correction, select the object again, brush, then track from there. A new pass replaces any masks it crosses. Avoid long passes across cuts.
4. Choose **New foreground layer** for a silent copy above the other tracks. Put an editable title between this copy and the original. Unmasked frames on the copy default to transparent. For a direct cutout use **Mask selected clip**. **Invert** keeps the background and leaves a hole where the object was. Place a different image underneath to fill the hole.
5. **Apply masks** saves the edit as one undoable transaction. Select the resulting clip to edit or remove its masks. Save the project and keep the original media. The JSON stores the masks, so reopening, scrubbing and native-media export do not need the model. Changing a shot to a different asset clears its masks.

The model and runtime load on first selection from the editor origin. Frames stay in the browser. Selection needs WebGL 2 even with CPU inference. Manual painting is available without the model. New masks use up to 512 pixels on their long edge. The limits per clip are 600 windows, 96 Mi pixels total and 16 MiB of encoded mask data. Each pass can advance up to 300 frames. Split long shots before tracking.

**Agent workflow.** Use the `set_roto` edit with clip `id` and a `roto` object containing `width`, `height`, `invert`, `passthrough` and `frames`. Clear it with `roto: null`. Each frame has inclusive `start` and exclusive `end` in source ticks (240,000 per second) and `alpha` containing zlib-compressed row-major 8-bit coverage encoded as hex. For example, Python can produce this field with `zlib.compress(mask.tobytes()).hex()` for a single-channel uint8 array. Use sorted non-overlapping windows. The Rust renderer bilinearly samples coverage and multiplies the existing source alpha before effects. This preserves the mask through trimming, splitting and retiming. Projects with masks require schema 4. Older native builds cannot render them.

For a local web build run `npm install` and `npm run stage-roto` inside web after building WASM. Staging checks the model SHA-256. Supply a local copy via `ROTO_MODEL` for offline staging. The model is [MagicTouch float32 v1](https://ai.google.dev/edge/mediapipe/solutions/vision/interactive_segmenter).

### Put a title behind a person

Use [person_matte.py](../scripts/person_matte.py) on a single constant-rate shot. It runs Robust Video Matting locally on CPU and writes a silent video with transparency. The original picture stays on the bottom track, editable lettering sits above it, and the cutout covers the lettering wherever a person moves in front. The model estimates visible people together. It cannot pick an individual in a crowd or reconstruct a hidden background.

Install FFmpeg and ffprobe on PATH. In a Python 3.10+ environment, install the optional packages below. Supply a trusted [RVM MobileNetV3 FP32 ONNX model](https://github.com/PeterL1n/RobustVideoMatting/releases/tag/v1.0.0) separately. Review the [upstream license](https://github.com/PeterL1n/RobustVideoMatting#license) before use. The tested rvm_mobilenetv3_fp32.onnx file has SHA-256 `88d4531297118f595bf2fd60f6f566aec2e559393802d1f436c380f0cbbd2828`. No weights are bundled.

```sh
python3 -m pip install numpy opencv-python-headless onnxruntime
python3 scripts/test_person_matte.py
python3 scripts/person_matte.py shot.mp4 person.mov --model rvm_mobilenetv3_fp32.onnx
python3 scripts/person_matte.py shot.mp4 background.mov --model rvm_mobilenetv3_fp32.onnx --invert
```

Choose a fresh output path. Load the MOV in the native editor. For small projects, use a .webp filename to create a lossless animated WebP with alpha. Import it as video and trim to the source duration. The editor has a shared 128 MiB decoded animation budget (width × height × frames × 4 bytes per animation). WebP timing is millisecond precision. Use MOV for larger jobs or subframe retiming.

To create an edit batch, use the source file referenced by the selected clip and write the cutout inside the project directory. For a shot on track 0 with text on track 1, use an empty track 2.

```sh
python3 scripts/person_matte.py shot.mp4 person.webp --model rvm_mobilenetv3_fp32.onnx \
  --project cut.json --clip shot-001 --track 2 --grow 1 --feather 0.8 > overlay.json
video-editor check-edits cut.json overlay.json
video-editor apply cut.json overlay.json
```

The batch checks the original clip window and copies its source offset, transforms, grade and timing to a separate silent clip. Apply before pairing cut transitions. Changes to the original after that point must also be made to the copy. For a standalone inverted cutout, hide or replace the underlying footage so the hole shows through.

Each invocation resets temporal state. Split at hard cuts and bake in rotation first. The default analysis scale targets a 480-pixel long edge. Increase `--ratio` up to 1 for fine detail. Adjust `--grow` in signed pixels and `--feather` in pixels of Gaussian sigma. Scrub hair, fast limbs and occlusions against a contrasting background. Source colors are preserved, so edges can carry some of the original background when moved to a different scene.

### Optional local tools

Run from the source checkout. Install NumPy, OpenCV and FFmpeg for vision work. Text sampling also requires Tesseract. The box is normalized x, y, width, height. Start on a constant-rate trimmed shot at the target clip's first frame. Limit processing with `--count` (default 300). Check tracks at occlusions and scene changes.

```sh
python3 scripts/vision.py camera shot.mp4 camera.json
python3 scripts/vision.py track shot.mp4 pin.json --clip insert --box 0.12,0.2,0.5,0.45
python3 scripts/vision.py matte shot.mp4 alpha.mov --box 0.1,0.1,0.8,0.8
python3 scripts/vision.py interpolate shot.mp4 smooth.mov
python3 scripts/vision.py text shot.mp4 words.json --step 10
blender -b -noaudio --python-exit-code 1 -P scripts/blender-title.py -- examples/title-scene.json title
```

Tracking emits a set_surface batch. Camera estimates and OCR are analysis data. GrabCut and optical flow produce a silent alpha pass or silent double-rate video (2N−1 frames). Inspect edges and fast motion. Blender 4.3 renders real beveled type, lights and camera keys to an editable title.blend, PNG sequence and transparent QuickTime Animation (ARGB) title.mov. Supply a font path relative to the JSON if desired. Use a new output directory and `--scene-only` to skip rendering. Import the MOV on a higher track in the native editor. Use a high sample count for delivery.

## Review and reuse

```sh
video-editor render cut.json export.mp4
video-editor review cut.json export.mp4 > qc.json
video-editor library-add vault cues.json --kind edits --name impacts --tags rhythm,bass --notes "Check second cut"
video-editor library-find vault impacts --kind edits
python3 scripts/studio-smoke.py target/release/video-editor
```

Review expects a full-length export. It checks frame count, holds around joins, audio overloads before limiting, missing audio and caption boundaries. Verify intentional pauses and watch with sound. Library records include file hashes, paths, dates and notes. Use `--restore new-file.json` on a unique match. Each snapshot covers a single file. Save linked media and fonts separately.

## Compare native CPU renderers

The CPU renderer composites layers as they arrive, reuses a full-size opaque first layer as the canvas when possible, and shares decoding for clips at the same source time on the same asset. Filters and grades stay independent. Staggered clips still need separate decoders. GPU dispatch retains its layer stack for fallback.

On Linux, compare two optimized native-media builds with the same FFmpeg SDK, project, assets and fonts. Run on an idle machine. The end frame is exclusive.

```sh
RAYON_NUM_THREADS=4 python3 scripts/compare-cpu.py ./before ./after project.json --end 46
```

This runs the CPU frame audit three times per build in alternating order. Each run opens a new editor process. The script compares every rendered RGBA hash and stops at the first difference. It reports median wall time and median peak resident memory for each build. The audit includes project loading, decoding, compositing, hashing and diagnostic output. Video encoding and audio mixing are separate. Include a single clip, an actual layered project and a repeated-source stress test when judging performance.
