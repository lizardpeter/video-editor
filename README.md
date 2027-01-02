# Video Editor

[Build targets and shared engine](docs/architecture.md) · [Desktop downloads](docs/distribution.md) · [Web editor](https://lizardpeter.github.io/video-editor/)

![The shared GPUI workspace with the Studio Motion sample](docs/workspace.png)

[Editing and shortcuts](docs/editing.md) · [Browser screenshot](docs/web.png) · [Compact layout](docs/compact.png) · [Open the sample project file](examples/studio-motion.json)

Double-click **video-editor.exe** or open a project JSON with it. The same executable accepts CLI commands. **Edit**, **Create** and **Color** change the tools on the right. The left panel keeps its selected tab.

New projects start at **60 fps**. Under **Project → Project format**, choose a frame rate from 24 presets or enter a custom numerator and denominator. The CLI accepts whole rates, standard fractional labels and exact ratios such as `--fps 120`, `--fps 23.976` and `--fps 24000/1001`. Saved projects retain their frame rates.

[Reusable templates](docs/templates.md) · Bind two shots and editable text to a beat with Subject switch.

[Short-form production](docs/production.md) covers reference analysis, beat editing, effects, cached drafts, tracking, 3D titles and export checks.

[Paint a mask](docs/production.md#paint-a-source-mask) on desktop or web. [Rotoscope an object](docs/production.md#rotoscope-an-object) in the browser’s **More tools** view with click selection, paint corrections and forward or backward tracking.

[Put titles behind people](docs/production.md#put-a-title-behind-a-person) with optional local AI cutouts and editable timeline layers.

Native Rust video editor for humans and AI agents. Read-only media references, non-destructive versioned JSON projects, atomic edit batches, deterministic timeline and animation curves, native desktop timeline/inspector, still-frame preview and MP4 render.

[Animate a perspective corner pin](docs/surface-pin.md) to place footage on a moving surface and fly into the next shot. Try the [example project](examples/surface-pin.json) in the browser or a native-media build.

## Build (Linux development)
Install Rust, C build tools, nasm, pkg-config, libx264-dev, libass-dev, and X11/Wayland development libraries.

```sh
cargo build --release --features desktop
bash scripts/build-ffmpeg.sh target/release/media
target/release/video-editor project.json
```

Desktop and web share a [GPUI workspace](docs/architecture.md). The desktop UI uses D3D11 on Windows, wgpu 31 on Linux and the Apple backend on macOS. The video compositor uses wgpu 31 or CPU. Packaged desktop builds include the native libav integration and application-local FFmpeg 9.1 tools. See [distribution](docs/distribution.md) for dependencies and licenses.

```sh
target/release/video-editor new project.json --seconds 10
target/release/video-editor import project.json footage /path/to/footage.mp4
target/release/video-editor add-clip project.json clip-1 footage --duration 1200000
target/release/video-editor inspect project.json --frame 30
target/release/video-editor preview project.json frame.png --frame 30
target/release/video-editor render project.json output.mp4
```

Time unit: 240,000 ticks per second. Agents can apply JSON batches with `apply project.json edits.json`.

```json
[
  {"op":"move_clip","id":"clip-1","start":240000,"track":1},
  {"op":"add_caption","caption":{"id":"caption-1","words":[
    {"text":"Hello","start":0,"end":72000},
    {"text":"world","start":72000,"end":144000}
  ]}}
]
```

Caption timings can come from TTS or forced alignment. Reference rendering uses native font rasterization and frame-sampled word timings, with linear/hold position curves only. CSS Bézier and spring curve evaluation are available in the core.

## Native FFmpeg SDK and font library

```sh
bash scripts/build-native-ffmpeg.sh target/ffmpeg-sdk
export PKG_CONFIG_PATH="$PWD/target/ffmpeg-sdk/lib/pkgconfig"
export LD_LIBRARY_PATH="$PWD/target/ffmpeg-sdk/lib"
cargo build --release --features native-media,desktop
target/release/video-editor media-info /path/to/video.mp4
target/release/video-editor decode-frame /path/to/video.mp4 frame.ppm --frame 15
target/release/video-editor font-list
```

The native-media feature uses the pinned LGPL FFmpeg SDK for probing and sequential frame decoding, independent of CLI subprocesses. The temporary FFmpeg command renderer is still used for preview/export. Native hardware frames, seeking, encoding and composition are upcoming. See [font library](docs/fonts.md).

Drop TTF/OTF files into the executable's `fonts/` directory; repository fonts are automatically included when building. No font install is required. Use `font-default <id>` to set a local default. Captions can specify `font_id` to lock exact font bytes across machines.

## Acceleration
Native-media builds now use our shared compositor for preview/export. Default Auto prefers Vulkan hardware and falls back to multithreaded CPU. Select `--acceleration auto|gpu|cpu` or the desktop toolbar setting. See [acceleration details](docs/acceleration.md). Native decoding now negotiates available hardware APIs with CPU fallback. Export probes hardware encoders and falls back to CPU libx264 if unavailable or unsuccessful.

Native desktop builds use persistent in-memory preview sessions with automatic scrubbing and silent playback. Keyframe seeking accelerates large timeline jumps. Audio-synchronized playback is not yet implemented.

See [animation and frame-range rendering](docs/animation.md) for CSS easing, keyframe transactions and distributed PNG rendering.

## Cross-platform
Native compositor selects Vulkan on Linux, Vulkan or D3D12 on Windows, Metal on macOS. The WebAssembly build uses the shared Rust project, timeline, font and CPU compositor with a WebGPU bridge. See `docs/platforms.md` for build and capability details.

## Downloadable builds
See [Build downloadable editor](https://github.com/lizardpeter/video-editor/actions/workflows/distribution.yml) for Windows x86-64, Linux x86-64 and web archives. See [distribution instructions](docs/distribution.md) for dependencies and hosting.

The [web build and deployment](https://github.com/lizardpeter/video-editor/actions/workflows/web-deploy.yml) runs independently of the native package jobs.

## Studio motion example

Open [examples/studio-motion.json](examples/studio-motion.json) in the native editor or import the JSON project in the browser. This four-second, 960×540 composition uses only generated media and the bundled Futura font, so no external footage needs relinking. Inspect the headline's independent entrance, drift, emphasis and exit layers, the staggered character/word reveals, the animated accent and the shared typography controls.

With a native-media build:
```sh
video-editor validate examples/studio-motion.json
video-editor preview examples/studio-motion.json studio-frame.png --frame 60
video-editor render examples/studio-motion.json studio-motion.mp4
```

See [animation documentation](docs/animation.md) for reusable motion stacks, editing and capture.

## Speech-synchronized subtitles

The editor can import a transcript as an ordered JSON array of words in **project timeline ticks** (240,000 per second). Grouping is atomic, preserves timing and spelling, and rejects invalid or overlapping caption groups. The default style highlights the spoken word in yellow and gives it a 12% animated pop; every group remains editable. Set the maximum number of words per group, and optionally a pause threshold, maximum group duration, punctuation breaks and full caption style in a grouping options JSON. Choose the exact font hash using `font-list`.

```sh
video-editor caption-import project.json words.json --words-per-caption 3 --font-id 7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6
video-editor render project.json captioned.mp4
```

Example transcript: `[{"text":"Hello","start":0,"end":60000},{"text":"world","start":60000,"end":120000}]`. In the browser, choose the default font in Fonts, then open Agent > Timed transcript captions and import that JSON. The browser offers WebCodecs WebM and optional local FFmpeg WASM MP4/MOV export; native export is recommended for long or high-resolution projects.

For automatic speech recognition, the optional Python adapter uses Faster Whisper and the native editor's mixed timeline audio (so cuts are already reflected in word timing). Install its dependency in a separate Python environment; model weights are downloaded or loaded from a local path. CPU INT8 and CUDA FP16 are supported, with automatic fallback from a CUDA runtime error. No font installation or system FFmpeg is required for the native editor.

```sh
python -m pip install faster-whisper
python scripts/auto-caption.py target/release/video-editor project.json words.json --model large-v3 --device auto --words-per-caption 3 --font-id 7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6
target/release/video-editor render project.json captioned.mp4
```

Use `--transcribe-only` to review/correct the JSON before importing. The transcript is retained if caption preflight fails. Word timings are ASR estimates; boundary repairs are counted explicitly. Run this after making timeline cuts, since captions are project-relative and do not automatically follow subsequent clip edits. The adapter is not bundled into the browser or standalone executables, and model inference is not yet part of CI. Native CI tests real media import, subtitle rasterization and MP4 export using a known transcript; web CI tests grouped imports, font selection and actual highlighted pixels.

### Narration generated by TTS Render
Use the [TTS Render project](https://github.com/lizardpeter/tts-render) to generate the voice and word timing. Import the matching raw WAV and place it on the timeline, then import its version-1 `word-timing.json`:

```sh
video-editor import project.json voice mw3.wav
video-editor add-clip project.json narration voice --start 240000 --duration 1200000 --track 1
video-editor caption-import project.json word-timing.json --clip narration --words-per-caption 3
```

The example duration is illustrative; use the actual probed asset duration or desired trimmed duration. The editor converts integer sample indices directly to project ticks using rational rounding, then clips words to the source range and maps them through the narration clip's timeline start. It rejects unsupported schema versions, invalid or overlapping samples, false transcript coverage, absent audio and a greater-than-10-ms duration mismatch when the timing manifest supplies a duration. Use the matching raw WAV; duration alone does not establish audio identity. Experimental/native attention timing or missing transcript coverage requires explicit `--allow-experimental-timing` after review. A forced-alignment result does not independently prove every word was spoken.

Browser: import the WAV into the media pool and insert it on the timeline. In Agent > Timed transcript captions, choose the corresponding narration clip from the dropdown and import the timing manifest. No ASR re-transcription is required for this workflow. Native CLI and browser share the import implementation. TTS captions are now linked to the narration clip: the complete grouped source transcript is retained, and visible timeline captions are projected from its current source window. Move, trim, split, duplicate and remove operations update the projection atomically. Extending a trim restores hidden words. Splitting a word at the cut clips its interval on both sides; each split segment retains the source groups for later extensions. Independent ASR timeline transcripts remain unlinked.

Caption styles now accept `offset_x` and `offset_y` as fractions of the canvas dimensions, relative to the original bottom-centered position; the final caption bounds are clamped inside the canvas. Both inspectors expose placement and pop duration. `set_caption_words` and `remove_caption` are atomic edit operations; the browser supports editing word-timing JSON and deleting individual groups. For linked groups use `set_linked_caption_words` with source-domain ticks, including words currently outside the trim. `set_all_caption_styles` applies a complete style across all groups, including hidden source groups. Both inspectors expose global style copying. These edits do not modify the narration media.

The project stores canonical `caption_links` alongside the derived visible `captions` array. Validation rejects stale projections and orphaned links. Editing should use transactions, not manually modify only the visible array. Links associate a clip ID, not a content hash; relinking still requires the same recording. Overlapping narration clips can produce overlapping captions; automatic dialogue-lane layout is not implemented.

### Browser delivery options

Deliver now exposes filename, encoder backend, container, bitrate, keyframe interval, rate control, latency, audio inclusion and audio bitrate. The WebCodecs path supports explicit VP8, VP9 or AV1 WebM and probes each requested configuration; hardware preference is independent of compositing. The optional FFmpeg WASM path uses a locally hosted pinned single-thread core (no Worker wrapper, server-side processing or runtime CDN), with H.264/AAC MP4, VP9/Opus WebM and ProRes/PCM MOV targets. CRF and speed controls are enabled where applicable. Resolution and FPS default to project settings but can be overridden in Deliver. WebCodecs MP4 muxing supports H.264, HEVC and AV1 with optional AAC, conditional on device codec support. The pinned Mediabunny packet muxer is bundled locally; no FFmpeg or Worker is used in this path. Use Check device codecs to probe the current resolution, rate and encoder settings. Explicit codec selection never substitutes another codec; automatic selection tries H.264, HEVC, then AV1. MP4 with audio requires AAC support; otherwise select FFmpeg or explicitly disable audio. AAC priming behavior is browser-dependent; sample-exact cross-device gapless behavior has not been established. The FFmpeg path currently stages at most 256 MiB of raw RGBA and blocks the browser main thread during encoding; cancel is effective before encoding only. Use the native application or WebCodecs for longer jobs. FFmpeg core includes GPL components; see upstream build and licensing sources included with the staged runtime. Browser CI tests real MP4/MOV output and rejects Worker construction. Run `cd web && npm install && npm run stage-ffmpeg && npm run stage-mp4` before local browser testing or packaging.

The MP4 path retains encoder decode order, validates all video presentation timestamps and writes fast-start MP4 locally. It avoids raw-frame staging, but the existing 512 MiB encoded-video and 128 MiB encoded-audio limits and in-memory muxing still apply. Hardware acceleration is a WebCodecs preference, not a guaranteed hardware device assertion. CI exercises the codecs advertised by its browser; real-device HEVC/AAC availability must be checked separately.

Delivery supports independent output dimensions (HD, Full HD, QHD, UHD, vertical, square, or custom), rational frame rates including 23.976/29.97/59.94, and an optional in/out interval. Output defaults to fitting with black bars; an explicit Fill option center-crops without stretching. The project is rendered at its original canvas resolution and then rescaled, so upscaling does not add source detail. The shared temporal sampler evaluates the selected output frame clock directly, including shutter samples clamped to the export interval. Audio is mixed only within the requested interval on the original sample clock. The range is rounded to the next whole output frame; video can consequently extend by less than one frame past the audio range. Standalone WAV export continues to export the full timeline. No timeline edits, workers, or uploads are required. Tests verify delivery dimensions, frame count, exact range PCM and unchanged project state.

Video delivery now presents an inline playback dialog with explicit Download video and Open video links. The result's object URL is kept alive while the page is open, even if the preview dialog closes; a subsequent completed export replaces the previous result. This avoids prematurely revoking Safari's temporary media URL. Preview depends on browser decoder support and is independent of downloading the encoded file. Last export reopens the result without re-rendering. Browser tests check delayed playback and downloads for MP4 and WebM.

Delivery profiles include eight built-in output configurations plus up to 64 custom presets stored in local IndexedDB (session-only if storage is unavailable). Apply and save are explicit; profiles never modify the editable project, filename or in/out range. The delivery summary distinguishes project raster, requested output raster and scaled picture size. A target-bitrate file size estimate uses the same automatic bitrate as WebCodecs and accounts for audible clips in the export interval; CRF and ProRes exports have no reliable pre-encode estimate. Framing defaults to Fit, with optional centered Fill cropping, not stretching. Very extreme aspect ratios that exceed compositor limits are rejected. Export resizing still occurs after rendering the original project raster; it is not a high-resolution rerender of text and graphics. All operations stay local and worker-free.

### Default video and standalone audio delivery

The browser Deliver workspace starts with WebCodecs H.264 MP4, match-project resolution and rate, hardware preferred, 192 kbps AAC-LC when audible audio is included. The Match project preset uses the same defaults. Automatic WebM is still available as a separate preset; explicit H.264 selection never silently substitutes another codec. Embedded audio is displayed as AAC-LC (MP4), Opus (WebM) or signed 16-bit PCM (FFmpeg ProRes MOV). The mixer remains 48 kHz stereo. Video codec and AAC encoder availability depend on the device; use the explicitly selected FFmpeg MP4 backend when needed, subject to its raw staging limit.

Standalone audio export offers M4A/AAC-LC (default), WAV/Float32 PCM, FLAC/24-bit PCM, MP3, and Ogg Opus (.opus), with an independent filename and bitrate for lossy formats. Deliver audio follows the selected in/out range; the quick Export WAV button still exports the full timeline. Float32 WAV preserves the mixer samples, whereas 24-bit FLAC compresses the integer-quantized mix losslessly. Compressed audio-only formats use the directly loaded, single-thread FFmpeg WASM core; no video staging, Workers or uploads. Encoding can temporarily block the page. Browser CI tests actual file signatures and default controls; hardware and device playback still require device-specific verification.

## External agent production workflow

See [agent-facing editing contract](docs/agent-workflow.md) for deterministic project/timeline reports, transaction preflight and revision checks, headless frame inspection, pre-clamp audio overload diagnostics, and source-linked TTS captions. The external AI agent makes all creative and quality-control decisions; the editor only executes explicit commands and reports measurements.

## SDR range, floating audio and transparency

Native YUV decoding now reads frame and codec color-range/matrix metadata before full-range RGBA8 conversion; untagged YUV uses limited range and an HD/SD matrix heuristic (legacy YUVJ implies full range). This is SDR matrix/range handling, not HDR/ICC/transfer-function conversion. Native `render-range project.json output.mp4 [--full]` explicitly converts RGB to BT.709 YUV limited or full range and signals matching metadata using software H.264; GPU composition remains available. Browser FFmpeg delivery offers the same explicit range control, while WebCodecs retains automatic encoder behavior. Native `mix-audio` and browser WAV export retain finite Float32 headroom; ordinary playback/compressed delivery still saturates at nominal full scale. Use `audit-audio` to locate overloads.

Opt into transparent canvas using `[{"op":"set_transparent","transparent":true}]` or the browser project format checkbox. CPU/Vulkan/WebGPU use straight-alpha source-over and retain alpha in native preview/PNG sequences and browser PNG snapshots. Native `render-alpha project.json output.mov` writes ProRes 4444, and `render-alpha project.json output.gif --gif` produces animated palette GIF with binary alpha threshold 128. Transparent motion blur is now supported using bounded premultiplied accumulation. Browser FFmpeg offers GIF and ProRes 4444 delivery; ordinary opaque MP4 rejects transparent projects rather than silently flattening them. The original default remains opaque black canvas. See portable image decoding below. The current pipeline is RGBA8, not 10/16-bit or HDR.

### Portable image import and browser encoder stability

GIF and animated WebP are imported as silent timed clips on native and browser builds. Browser ImageDecoder uses actual decoded frame durations; the shared Rust GIF/WebP decoder is used on devices without ImageDecoder, with complete composited RGBA frames, single-cycle timing and a 128 MiB decoded cache limit per animation (also an aggregate limit in the native rendering session). Zero duration frames use 100 ms; the two decoders may differ for unusually short delays. Files are detected by signature rather than MIME alone. Existing image assets explicitly marked as stills use the first frame.

JPEG XL still images are decoded with pinned jxl-oxide 0.12.6 in both native and WASM, with alpha retained in the current RGBA8 pipeline. Embedded ICC profiles are not transformed into the project color space yet; high bit depths and HDR are reduced to RGBA8 and animated JPEG XL is not supported. Tests use an original lossless RGBA fixture and exact rendered pixel assertions. No Workers or remote media processing are introduced.

Browser software VP9 encoding reproducibly crashed the tab during the alpha test. Both software VP9 options are disabled pending a safe encoder implementation; opaque WebCodecs WebM stays available. Transparent GIF and ProRes 4444 remain selectable through FFmpeg WASM. Standalone Ogg Opus now uses WebCodecs and explicit Ogg muxing instead of the crashing WASM libopus encoder. The browser must support WebCodecs Opus for that format. Native and browser VP9 alpha export remain outstanding.

### Lossless animated WebP export

The native `render-webp project.json output.webp` command and browser Deliver → Portable image encoder → Animated WebP (or the Animated WebP preset) encode full-canvas VP8L frames using the same Rust encoder. RGBA8 is retained losslessly, including partial alpha; the animation loops indefinitely and contains no audio. Frame delays are rounded cumulative millisecond boundaries, including fractional FPS, without accumulating per-frame rounding error. The encoder retains one rendered frame at a time, limits output to 128 MiB and 10,000 frames, and never overwrites a native output file. Browser jobs yield between frame groups and can cancel between frames; no Workers or FFmpeg WASM are required. Portable animated WebP decoding now requests RGBA even for files with opaque cropped frames and an omitted VP8X alpha flag, using a transparent canvas background. This avoids flattening uncovered regions to black. The latest tests include exact native and browser WebP encode/reimport pixel comparisons and unequal frame durations.

### Progressive web playback

All MP4 render paths (native, browser WebCodecs and FFmpeg), M4A audio and ProRes MOV exports use fast-start metadata ordering (`moov` before `mdat`). Browser WebM places SeekHead, Info, Tracks and Cues before media clusters, with validated relative offsets. `media-report` exposes `container_layout.metadata_before_media`, top-level box offsets and fragmentation for MP4-family files; tests inspect actual encoded files. These are finite progressive-download files, not adaptive HLS/DASH streams. Actual streaming playback also depends on server MIME, byte-range support and client codec compatibility.


### Optional master audio effects

The native-media and browser mixers share a 48 kHz stereo Float64 DSP stage after clip automation, ducking and summation, before output saturation. In the project panel, Master audio effects exposes up to eight peaking parametric EQ bands (frequency, Q, gain), stereo-linked peak-envelope compression (threshold, ratio, attack, release, makeup), and a stereo-linked sample-peak limiter (ceiling, release). Effects are bypassed by default; existing projects remain unchanged. The limiter has instantaneous attenuation and smoothed recovery; it is not an oversampled true-peak limiter and cannot guarantee a post-codec true-peak ceiling. Final encoded loudness and true peak can be checked with `media-report --loudness`.

Agents can apply the same settings atomically:
```json
[{"op":"set_master_audio","settings":{"eq":[{"hz":1000,"q":1,"gain_db":-3}],"compressor":{"enabled":true,"threshold_db":-18,"ratio":3,"attack_ms":10,"release_ms":100,"makeup_db":0},"limiter":{"enabled":true,"ceiling_db":-1,"release_ms":80}}}]
```
These are illustrative settings, not automatic mastering. Use an empty settings object to reset. The native session and browser processor retain filter state across blocks and pre-roll from timeline zero for exact selected-range output; long ranges can require processing earlier audio. Float32 WAV retains headroom unless intentionally limited. Audio audits measure the post-effects signal before output saturation. The legacy FFmpeg-only renderer rejects active effects. Buses, noise reduction, look-ahead and true-peak limiting remain future work.


### Independent track processing

The project can specify up to 32 independent track audio chains, each with its own eight-band parametric EQ, compressor and sample-peak limiter. The browser project panel selects the master or a track; the native inspector exposes individual track sections. An agent can apply `[{"op":"set_track_audio","track":1,"settings":{"eq":[{"hz":1000,"q":1,"gain_db":-3}]}}]` and reset with an empty settings object. Locked tracks reject effect edits. The shared timeline mixer sums clips with gain, fades, pan and ducking into the affected track, processes its effects, then sums processed tracks into the mix before master DSP. Unprocessed tracks retain their existing accumulation path. Track effects are stateful, consume silence through gaps, and never leak tails from muted or non-solo tracks. Selected-range processing pre-rolls from timeline zero. Existing projects without active track effects retain their previous mix. Tests cover track isolation, mute/solo, lock validation, block partition independence and real browser range export. No separate audio buses, sends or per-clip effects are introduced yet.


### Dialogue cleanup and cutoff filters

Every track or master chain now offers optional second-order Butterworth high-pass and low-pass filters (12 dB/octave; cutoff 20–20,000 Hz or 0 for bypass), a stereo-linked noise gate with hysteresis, attack, hold, release and adjustable attenuation, and a frequency-selective de-esser with cutoff, threshold, ratio, maximum reduction, attack and release. The fixed processing order is cutoff filters → peaking EQ → gate → de-esser → compressor → sample-peak limiter. De-essing attenuates a high-pass component by subtraction rather than compressing the entire signal. These are conventional DSP tools, not ML-based voice isolation or broadband noise restoration. All new fields default to bypass; they retain state across blocks and range pre-roll.

Agent example (illustrative, not automatic settings):
```json
[{"op":"set_track_audio","track":1,"settings":{"filters":{"highpass_hz":80},"gate":{"enabled":true,"threshold_db":-45,"hysteresis_db":6,"range_db":24},"deesser":{"enabled":true,"hz":6000,"threshold_db":-24,"max_reduction_db":6}}}]
```
Both native and browser project inspectors expose the controls. Regression tests measure filter attenuation at low/high frequencies, passband gain, gate attenuation, high-frequency de-essing, and block partition invariance. Browser integration exercises real imported audio. True-peak limiting, per-clip effects, sends and spectral noise reduction remain outstanding.


### Clip effects and explicit loudness planning

The same DSP settings can be attached to individual clips with `set_clip_audio` (id, settings), in addition to tracks and master. The browser effect-target selector and desktop inspector expose audio-bearing clips. Clip effects process source samples before gain, fades, pan and ducking; filters start at the clip in-point and stop at its out-point. Split and duplicate copy the settings, but the newly created clip starts a fresh effect state. Track effects continue across gaps. Output gain (-60 to +24 dB) is available on all chains immediately before the optional sample-peak limiter.

Native agents can explicitly request `video-editor loudness-plan project.json --target-lufs -16 --ceiling-dbtp -1.5`. It measures the actual Float32 timeline mix with FFmpeg loudnorm, proposes a bounded linear master gain constrained by measured true peak, renders temporary PCM with that gain and remeasures it. It reports the original revision, initial and proposed measurements, target and peak flags, and atomic edit array. It does not modify the project. An enabled master limiter is rejected because its nonlinear response invalidates the linear gain assumption. Silent or non-finite loudness cannot be normalized. Peak-limited material may not reach the requested target. Review the proposal, apply edits explicitly with the revision guard, then verify the compressed export with media-report. This is not a true-peak limiter or automatic mastering. Browser controls support output gain; the two-pass measurement planner is currently native-only.


### Direct-resolution browser delivery and procedural graphics

Clip sampling supports nearest, bilinear and alpha-aware Catmull-Rom bicubic. CPU, WASM, native GPU and WebGPU use matched integer interpolation; existing project sampling settings are retained. Bicubic is a 16-tap reconstruction filter, not an area-integrating antialiasing filter for extreme downscales.

Browser delivery now renders at the fitted output composition dimensions, scaling timeline-pixel translations and regenerating caption rasters before final padding/cropping. When the fitted composition is larger, an isolated delivery project rerasterizes procedural shapes and titles with proportional font size, padding, outline, shadow, glow, reveal slide offsets and checkerboard size. The generated raster scale is bounded by 4x and existing generator/style limits (4096 pixels per dimension, maximum 512 px font, blur and other style limits); it may be less than the requested output scale. Original layer geometry, source asset settings and project file are unchanged. Fit/Fill use even intermediate dimensions; intermediate composition is limited to 16 Mi pixels, or 8 Mi pixels for transparent motion blur. No flattened preview enlargement is used for ordinary delivery. Native render still uses the configured project canvas; arbitrary native delivery-resolution controls are not implemented by this change. Tests compare actual browser delivery pixels to the larger procedural source and check transparent padding, immutability and CPU/GPU bicubic parity.


### Timeline duration and marked delivery range

In the browser’s **More tools** view, the timeline toolbar has separate **Fit zoom** and **Fit duration** actions. Fit duration sets the project length to the last clip or caption word, rounded up to a project frame boundary (one frame for an empty project). Inserting media from the pool/source viewer or dropping media extends the timeline as needed instead of truncating the inserted range. The desktop inspector also exposes fit duration, and desktop media insertion extends the project.

Mark In (I) sets the start of the current frame; Mark Out (O) includes the current frame by setting the following frame boundary, capped at project end. Alt+X clears the range. Draggable ruler handles snap to project frames and can be nudged using arrow keys when focused. In/out timecode entry uses nominal non-drop-frame HH:MM:SS:FF (not SMPTE drop-frame at fractional rates). The stored out value is an exclusive boundary. Marks are saved in the optional project `timeline_range` object, undoable and non-destructive. Browser Deliver automatically selects Marked timeline range when marks change; Entire timeline and independent Custom in/out remain available. Browser audio delivery also accepts marked ranges; the quick WAV action remains full timeline. The native desktop can edit saved markers and offers Export marked MP4; the ordinary Export MP4 button still exports the full timeline. Shortening duration clips the range or clears it if empty; it still rejects truncating existing content. Agents can use `{"op":"set_timeline_range","range":{"start":240000,"end":720000}}` (null clears) and `{"op":"fit_duration_to_content"}` in atomic edit arrays. Auto-extension is a UI transaction combining set_duration with add_clip, so bare add_clip retains strict validation. Multiple timelines and drop-frame timecodes are not introduced yet.


### Native marked delivery

Use `video-editor render project.json selected.mp4 --marked` to export saved timeline markers. `mix-audio`, `render-range` (explicit SDR full/limited range), `render-alpha` (ProRes 4444 or GIF) and `render-webp` also accept `--marked`. Without the flag, these commands still export the entire timeline. A missing marked range is an explicit error. Native video frames use the same relative delivery clock and clamped shutter sampling as browser delivery; audio selects the corresponding absolute sample interval, retaining DSP pre-roll and history. No project or source media modifications are made. Native desktop provides a distinct Export marked MP4 action. Output uses the project rate and dimensions, and fixed-frame-rate video or animation may round the final partial frame to the container timebase. Native custom output-rate and size settings remain outstanding.
