# Agent-facing editing contract

See [short-form production](production.md) for reference timelines, marker transactions, effects, proxy drafts and output checks.

The editor is a deterministic execution and inspection engine. The external agent owns research, licensing decisions, scriptwriting, footage selection, narration generation, shot timing, design and revision. No AI inference is embedded in these commands.

Use [perspective corner pins](surface-pin.md) for screen replacements or transitions into a moving surface. The batch operations are `fly_to_full_frame` for an editable preset and `set_surface` for a custom path.

## Read, plan, apply, inspect

Use the native executable (build with `--features native-media` for media audits). All inspection commands produce JSON on stdout. Time is integer ticks (240,000 per second); frame indices are zero-based, end boundaries exclusive. Audio uses 48 kHz stereo, five ticks per sample frame.

```sh
video-editor project-report project.json
video-editor timeline-report project.json --tick 120000
video-editor check-edits project.json proposed-edits.json
video-editor apply project.json proposed-edits.json --expect-revision <revision-from-check-edits>
video-editor render-frames project.json review-frames --start 0 --end 30 --acceleration cpu
video-editor audit-frames project.json --start 0 --end 30 --step 5 --acceleration cpu
video-editor audit-audio project.json --start 0 --end 240000 --window-ms 250
video-editor render project.json final.mp4
```

- `project-report`: schema version, canvas, rational FPS, frame count, audio clock, asset references, missing file IDs, tracks, clip intervals, caption counts, SHA-256 of exact project JSON bytes.
- `timeline-report`: visible visual-layer samples (same transform sampling as renderer), audible clip settings, active caption groups and zero-based active word index or null. Audio eligibility is not a guarantee that samples are nonzero. This is state at one tick, not a rendered image.
- `check-edits`: apply all operations to a temporary in-memory project, validate and report proposed summary and original revision. No file changes. This checks project structure, not file decoding or artistic quality.
- `apply --expect-revision`: reject stale file hashes and validate the transaction before atomic replacement. This is an optimistic revision check, not a multi-process lock; agents should serialize writes.
- `render-frames`: exact full-resolution PNGs and a manifest in a new directory. Use `preview` for a single PNG.
- `audit-frames`: render selected frames through the real compositor, with exact RGBA hash, min/max/mean SDR luma code, near-black fraction (luma <= 8), near-white fraction (>= 247), nonopaque fraction, shutter sample ticks and central timeline context. At most 10,000 sampled frames. This is an objective observation, not a finding that a frame is aesthetically correct, that captions fit, or that a cut is bad.
- `audit-audio`: real mixed samples before output saturation, per-channel pre-clamp peak and overload count, output sample-peak and RMS dBFS, and full-scale sample count. Reports overall and fixed windows (10–60,000 ms, max 100,000 windows). Null dBFS denotes silence. These are sample-domain measurements, not LUFS, intersample true peak, or post-codec measurements. Agent decides whether to reduce gain or revise the mix.

Read the rendered images and listen to the exported audio/video; use the reports to localize possible issues. Preserve original media. The inspection commands never change the project.

## External narration

Generate narration and a word timing manifest through the separate TTS Render pathway. Import the actual resulting audio as a media asset, place its clip, then use `caption-import project.json word-timing.json --clip narration-clip --words-per-caption 3`. Timing is source-linked to the narration clip; see the caption documentation. The editor does not generate narration itself or decide what to say. Keep track of the audio file and timing manifest together; alignment accuracy and exact audio identity are the agent's responsibility.

## Remaining work

A production orchestrator should call these commands, maintain source provenance and licensing, inspect images/audio, revise and verify the final export. Caption geometry diagnostics, robust browser audio delivery, and full long-form production validation are separate follow-up improvements.

## Inspect the finished deliverable

```sh
video-editor review-sheet project.json review.png --start 0 --end 300 --step 30 --columns 5 --tile-width 320
video-editor media-report final.mp4 --decode --loudness
```

`review-sheet` produces a PNG with up to 100 aspect-preserving thumbnails, bounded by 16 Mi pixels, and an exact JSON index of frame IDs, timeline ticks, cell positions, dimensions and original RGBA hashes. It renders the project (not the compressed output); inspect the final exported file separately. Existing output files are never overwritten.

`media-report` examines the actual encoded file with the bundled FFprobe/FFmpeg binaries: byte length, SHA-256, container and per-stream metadata, optional full audio/video decode with error checking, and optional FFmpeg loudnorm input measurements for the first audio stream (integrated LUFS, true peak dBTP, loudness range and gate threshold). It writes no media and verifies file identity again after inspection. Silence/nonfinite loudness values are null. These are measurements of decoded exported audio, not an automatic normalization or pass/fail judgment; the agent decides targets and revisions. `audit-audio` remains the pre-clamp mix diagnostic and catches overload before encoding.

### Explicit mastering

Use `set_master_audio` transactions (see README) to apply parametric EQ, stereo-linked compression and sample-peak limiting. The editor never automatically chooses settings. `audit-audio` reports the post-effect mix before output saturation; disable the chain temporarily in a separate project to inspect the unprocessed mix. Verify encoded output with `media-report --decode --loudness`, because a sample-peak limiter does not guarantee codec true peak. The DSP pre-rolls from the start for range inspection, retaining identical history across arbitrary mix blocks.
