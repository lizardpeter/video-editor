# Build targets and shared editing code

Windows, macOS and Linux build the native Rust application. The desktop executable owns its window and event loop. WebAssembly exposes the same project engine to the browser. There is no desktop web server or browser launcher.

| Cargo package | Owns | Local dependencies |
| --- | --- | --- |
| editor-base | Curve sampling, color, raster math, rotation and scopes | None |
| editor-core | Timeline and transactions, audio mixing, effects, mask data, frame planning, text and asset formats | editor-base |
| editor-interface | Command planning, cut choices, mask placement and design tokens | editor-core |
| video-editor | Desktop and web adapters, CLI, FFmpeg, renderer dispatch and devices | editor-core, editor-interface |

New effects, edit semantics and timing belong in the shared packages. An adapter translates input into commands and presents the result. It should never independently decide how to split a clip, choose the next foreground track or size a transition. Cargo compiles the checked-in sources directly. The core build script indexes bundled fonts and presets. The root build script links native media libraries when selected.

## Target coverage

- Both UIs use the shared action planner for split, duplicate, remove, adjacent transitions and object-mask edits. All targets apply the same validated edit batches. Command-line tracking also uses the shared foreground constructor.
- The desktop uses eframe with native file dialogs, file drops, audio playback and native video export. The browser uses DOM controls, WebGPU or WASM, browser file handles and browser codecs. Both consume shared palette values and use Geist for workspace text.
- The two view implementations still have different layouts and tool coverage. Interactive point selection, brush tracking and mask painting are in the browser. Desktop can render stored masks, invert them, change coverage outside the keyed interval and remove them. The standalone native CLI offers CPU tracking with the optional model and Python worker. The model runtimes and tracking implementations still differ.
- Native decoding, device access, codec selection and the browser export path remain platform-specific. The desktop and browser also still have separate history and input handling. The renderer adapter and shader live in the root package.

## Verification

Run `python3 scripts/check-architecture.py` to check the package graph, including optional dependencies. Run `cargo test -p editor-base -p editor-core -p editor-interface` without FFmpeg. Run `cargo test --workspace --no-default-features --features native-media` with the SDK. Use `cargo build -p video-editor --release --features desktop,native-media --bins` for a native build and `bash scripts/build-web.sh` for WebAssembly. The browser smoke tests cover the actual web controls. Use the [CPU comparison](production.md#compare-native-cpu-renderers) to detect pixel differences across revisions.

One canonical Rust project model and edit API for the native editor and CLI. Original media is never rewritten or copied during import. Versioned JSON stores source references, clips, time intervals, keyframes and caption timing. Derived media and caches are separate. Outputs must be new paths. Add source fingerprints, relinking and multi-writer revision locking.

240,000 ticks per second represents common NTSC frame rates and 48 kHz samples exactly. Half-open intervals and stateless sampling enable deterministic seeking and frame-range rendering.

## Native media
Pin FFmpeg 9.1. Replace the initial application-local executable backend with direct libavformat/libavcodec/libswscale/libswresample integration via a narrow native ABI. Explicit frame ownership, hardware device negotiation, bounded decode queues and audio clock. No external installation.

## Composition and animation
Dedicated Vulkan offscreen compositor shared by preview and export; explicit color management, render graph, shader effects and texture cache. Typed animatable transforms, anchors, opacity, masks, path animations, CSS timing functions, spring, nested comps, stagger, loops and motion blur. wgpu UI is not the compositor.

## Web scenes
Optional isolated browser process for HTML/CSS/JS and Three.js, never required for native projects. Fixed viewport, seeded randomness, explicit virtual time, seekable timeline and alpha output. Network disabled by default.

## AI
Typed transactions, machine-readable errors/schema, CLI inspect and render, stable IDs and revision checks. TTS adapters produce audio references and word/phoneme timestamps; align existing narration when model timings are absent. Captions should support word-level highlights and animation, wrapping and presets.

Next: CI smoke tests and packaging; native libav integration; Vulkan render graph and playback; rich animation, text and web scenes.

## Implementation milestone: direct media I/O
The optional native-media build uses a C ABI shim against pinned FFmpeg 9.1 shared libraries; native import metadata and sequential video decoding are implemented with ownership-safe Rust wrappers. The portable font library validates and hashes exact font bytes, and shapes a text run with Rustybuzz. Native glyph rasterization and project font references remain separate from the temporary ASS renderer.
