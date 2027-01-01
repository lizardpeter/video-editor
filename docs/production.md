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
