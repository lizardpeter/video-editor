# Cross-platform engine

One Rust project model, transaction API, timing evaluator, fit geometry, font hash/shaping/rasterization and integer CPU composition. Native wgpu selects Vulkan on Linux, Vulkan or D3D12 on Windows, and Metal on macOS, trying additional adapters if initialization fails. Auto falls back to CPU. On browsers, WebGPU runs the same WGSL from the WASM module, with asynchronous device selection and readback. CPU fallback runs the exact same Rust pixel math in WASM without requiring threads or SharedArrayBuffer. Native CPU remains Rayon-parallel.

## Native builds
```sh
cargo build --release --features desktop
cargo test --all-targets
```
This builds the editor and CLI. The media backend still requires the bundled FFmpeg executables. Linux native SDK build is documented in README. Windows (UCRT64/MinGW GNU ABI) and macOS pinned FFmpeg SDK smoke builds are configured in CI. Distributable self-contained media/font packaging remains outstanding. The platform CI compiles the desktop and tests the shared core on all three OSes; separate native-media jobs build pinned FFmpeg and exercise decode, seek, preview, encode and range rendering on Windows/macOS. These new jobs must pass before claiming verified platform support. Physical GPU acceleration is not proven.

## Browser build
```sh
rustup target add wasm32-unknown-unknown
bash scripts/build-web.sh
python3 -m http.server 8080
```
Open http://localhost:8080/web/. Deploy static web files and pkg/ under HTTPS for WebGPU. No server is required for local preview. The browser uses File objects and object URLs; opening a JSON project requires relinking media by asset ID. Media sources are read only; no upload or remote fetching. Imported fonts are stored in origin-local IndexedDB, revalidated by SHA-256 on reload, with an explicit default. The most recent project JSON is automatically saved locally. Media bytes are never persisted; users relink original files after reopening. Browser storage quotas and eviction apply; save JSON separately for backup. Browser decoding uses HTML media elements and may differ in exact seek behavior from native FFmpeg. Supported codecs depend on browser. Browser export saves a composed PNG or silent VP8/VP9 WebM via WebCodecs. VideoEncoder is probed using hardware then software preferences; actual hardware usage is browser-controlled. Each frame is rendered at its exact timeline timestamp; output is verified for frame count and timestamps. The muxer writes finite WebM with duration metadata but no seek index. Export is cancellable and capped at 512 MiB encoded bytes. Browser playback uses an audio-device clock and shared Rust audio mixing; separate float WAV export is implemented. Audio muxing, WebCodecs decoding and FFmpeg WASM fallback remain outstanding. Browsers without a working WebCodecs encoder must use native export. No browser server-side processing is implied.

## CI
Windows, Linux and macOS build checks, WASM compilation and Chromium local-image preview / transactional editing / CPU pixel smoke tests. A Chromium software WebGPU parity test is also configured. Real physical GPU, DX12 and Metal performance/correctness validation remains required. Browser UI is a separate thin host, not a fork of the project model.

## Relinking between platforms
`video-editor relink project.json <asset-id> <local-media-path>` re-probes the replacement file and applies an atomic metadata transaction. All clips retain their asset ID, timing and animations. A mismatched kind or shorter replacement that invalidates a clip is rejected. The desktop media pool accepts the new path and relinks a selected asset. Browser relinking remains local, checks the duration against all existing trims before replacing the file reference, and uses file objects in memory. Newly added captions lock the currently selected default font ID when available. Imported fonts and the default selection are tested across browser reloads.

Bundled repository fonts are discovered recursively at build time and automatically available on browser startup. Native apps also scan their sibling fonts folder directly at runtime. Browser-local files require explicit browser file permission.

The distribution workflow builds portable Windows/Linux packages and a static WebAssembly package, with optional GitHub Pages deployment. See distribution.md. Browser WebM export now supports Opus audio when the browser provides the encoder.

Native Rust builds produce only an rlib and the executables, avoiding an unnecessary PE DLL export table. The web build explicitly requests a wasm cdylib and uses the exact wasm-bindgen CLI version selected by Cargo.

WebM exports include a SeekHead and video-keyframe Cue points. A browser regression test seeks forward, backward, and across indexed clusters and samples a presented decoded frame rather than relying on seeked alone.
