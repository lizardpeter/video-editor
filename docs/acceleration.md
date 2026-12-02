# Acceleration policy

Default Auto chooses a physical Vulkan adapter (discrete, integrated, virtual), not a software Vulkan adapter. GPU explicitly requires a usable adapter and fails rather than silently falling back. CPU avoids the compositor GPU entirely. The native-media build uses the same session/frame evaluator for preview and export. On Vulkan initialization, buffer limits, or reported dispatch/device failure, Auto recomputes the whole frame via the multithreaded CPU compositor. Backend and fallback reason are reported as JSON on stderr. Software Vulkan is allowed in parity tests only.

The initial compositor supports opaque canvas, straight-alpha RGBA8 layers, fit scaling (nearest-neighbor), clipping, deterministic integer source-over, position keyframes including CSS and spring, and caption overlays. GPU dispatches keep the canvas resident between layers and read it back once. It is not yet zero-copy decode/encode or HDR; source uploads and final readbacks are required. Native FFmpeg decoding probes codec-compatible hardware APIs, tests a real frame, then uses a fresh decoder; unsupported devices fall back to CPU. On decode error, restart in software and verify the last delivered timestamp before continuing. Hardware frames are downloaded before compositing. Export still uses the bundled CPU FFmpeg encoder/audio mixer. Linux SDK builds opt into VAAPI and NVDEC when their development headers are present; Windows/macOS packaging remains outstanding. GPU mode requires hardware composition, not hardware decode for every codec. CPU mode bypasses both. GUI preview is on demand; not real-time playback. Native session reuses decoders and lookahead, resets on backward seek; keyframe seeking is future work. CPU-only compile: cargo build --no-default-features --features native-media.

```sh
video-editor acceleration-info
video-editor preview project.json frame.png --frame 30 --acceleration auto
video-editor render project.json output.mp4 --acceleration cpu
```
