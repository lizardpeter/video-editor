# Architecture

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
