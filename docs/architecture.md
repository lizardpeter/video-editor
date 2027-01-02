# Build targets and shared editing code

Windows, macOS and Linux build the native Rust application. The desktop executable owns its window and event loop. WebAssembly exposes the same project engine to the browser. There is no desktop web server or browser launcher.

| Cargo package | Owns | Local dependencies |
| --- | --- | --- |
| editor-base | Curve sampling, color, raster math, rotation and scopes | None |
| editor-core | Timeline and transactions, audio mixing, effects, mask data, frame planning, text and asset formats | editor-base |
| editor-interface | Command planning, cut choices, mask placement and design tokens | editor-core |
| video-editor | Desktop and web adapters, CLI, FFmpeg, renderer dispatch and devices | editor-core, editor-interface |

New effects, edit semantics and timing belong in the shared packages. An adapter translates input into commands and presents the result. It should never independently decide how to split a clip, choose the next foreground track or size a transition. Cargo compiles the checked-in sources directly. The core build script indexes bundled fonts and presets. The root build script links native media libraries when selected.

## Desktop first

The PC application is the reference implementation. Build and test the full native path with native media and GPU support. Keep desktop performance and capabilities independent of browser constraints. Both the GUI and the agent CLI are native Rust executables. Neither requires a web server.

The desktop and WebAssembly entry points construct the same `Editor` in `src/workspace/mod.rs`. The shared GPUI root is `Workspace` in `src/workspace/view.rs`. Its widgets, timeline, inspector, program monitor, painting, keyboard shortcuts, undo and redo compile for both. Put new controls there and edit semantics in the engine. The host modules `native.rs` and `browser.rs` supply device, file and codec services. GPUI creates the browser canvas and selects WebGPU or WebGL2 for display. The browser media path uses WebGPU or CPU compositing. The PC uses direct native decode, GPU or CPU rendering and native audio devices.

Desktop preview keeps a session per project revision and renderer. A seek reuses the decoder and project. Edits, undo and redo invalidate it. Each opened project gets a fresh worker. The worker returns decoded pixels for display and scopes.

The default web entry point runs the shared workspace. The older DOM tools are reachable at `tools.html` for workflows such as model-assisted point selection, automatic brush tracking and advanced browser delivery. This is a migration path. New editing features belong in the shared application. Move existing specialist controls there with regression coverage before retiring their previous entry point. The native CLI provides optional CPU model tracking with its own runtime. Browser file handles cannot be recovered from project JSON. Relink files when changing pages.

## Verification

Run `python3 scripts/check-architecture.py` to check package dependencies and application entry points. With the repository served locally on port 8080, run `node web/shared-smoke.mjs` after building the web target to exercise the actual editor canvas. The packaged web build runs the same test. Run `cargo test -p editor-base -p editor-core -p editor-interface` without FFmpeg. Run `cargo test --workspace --no-default-features --features native-media` with the SDK. Use `cargo build -p video-editor --release --features desktop,native-media --bins` for a native build and `bash scripts/build-web.sh` for WebAssembly. The browser smoke tests cover the actual web controls. Use the [CPU comparison](production.md#compare-native-cpu-renderers) to detect pixel differences across revisions.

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

## Graphics paths

The editor uses GPUI 0.3. The standard Windows platform draws the interface with D3D11. macOS uses its Apple backend. Linux uses GPUI’s wgpu 31 renderer with X11 and Wayland support. The native compute compositor uses wgpu 31 with Vulkan on Linux, Vulkan or DX12 on Windows and Metal on macOS. The headless CLI can build without windowing dependencies.

Desktop and the web entry point render the same Rust workspace in `src/workspace`. Under 1020 logical pixels, Media and Inspector toggle the side panels. Under 720, an open panel replaces the viewer until closed. Browser-only **More tools** still has a separate HTML view.

On Linux with desktop and native media enabled, the preview worker uses GPUI’s hardware Vulkan device and queue for eligible single-sample frames. A small patch to the upstream renderer in `vendor/gpui_renderer_wgpu` associates a GPUI image with an owned GPU buffer and a dedicated atlas tile. The compositor writes channel order on the GPU. The first scanline establishes the tracked copy state, then a separate native Vulkan command buffer copies the remaining tightly packed rows, including odd widths. GPUI continues to own the window, swapchain and presentation. This removes readback of the finished preview frame. Source decoding, effects, glyph rasterization and input uploads still cost CPU time.

CPU mode, scopes, temporal accumulation, exports, other platforms and unavailable devices keep the pixel path. Set `VE_DISABLE_RESIDENT=1` to compare that path on Linux. Set `VE_TRACE_PREVIEW=1` for atlas diagnostics. Use `VE_TEST_VULKAN=1 cargo test --features native-media,desktop --lib` on a Vulkan test host to include software adapters and check atlas pixels against CPU composition. This checks correctness, not hardware frame rate.

Run `python3 scripts/check-architecture.py` to check package dependencies and application entry points. With the repository served locally on port 8080, run `node web/shared-smoke.mjs` after building the web target to exercise the actual editor canvas. The packaged web build runs the same test. Run `cargo test -p editor-base -p editor-core -p editor-interface` without FFmpeg. Run `cargo test --workspace --no-default-features --features native-media` with the SDK. Use `cargo build -p video-editor --release --features desktop,native-media --bins` for a native build and `bash scripts/build-web.sh` for WebAssembly. The browser smoke tests cover the actual web controls. Use the [CPU comparison](production.md#compare-native-cpu-renderers) to detect pixel differences across revisions.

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

## Graphics paths

The editor uses GPUI 0.3. The standard Windows platform draws the interface with D3D11. macOS uses its Apple backend. Linux uses GPUI’s wgpu 31 renderer with X11 and Wayland support. The native compute compositor uses wgpu 31 with Vulkan on Linux, Vulkan or DX12 on Windows and Metal on macOS. The headless CLI can build without windowing dependencies.

The preview worker returns an RGBA image. GPU compositing still maps a readback buffer, and the viewer converts the image to BGRA for the GPUI atlas. Retire stale images with Window::drop_image. A direct graphics implementation would need a texture presentation API, matching adapters, synchronization and lifetime management. Preserve CPU fallback, scopes and export parity.

Run `python3 scripts/check-architecture.py` and the shared browser interaction test after changes. For Linux desktop builds install the XKB, XKB-X11, X11-XCB, fontconfig, Wayland and ALSA development packages listed in the CI workflow.
