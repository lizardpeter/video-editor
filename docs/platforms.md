# Cross-platform engine

One Rust project model, transaction API, timing evaluator, fit geometry, font hash/shaping/rasterization and integer CPU composition. Native wgpu selects Vulkan on Linux, Vulkan or D3D12 on Windows, and Metal on macOS, trying additional adapters if initialization fails. Auto falls back to CPU. On browsers, WebGPU runs the same WGSL from the WASM module, with asynchronous device selection and readback. CPU fallback runs the exact same Rust pixel math in WASM without requiring threads or SharedArrayBuffer. Native CPU remains Rayon-parallel.

## Native builds
```sh
cargo build --release --features desktop
cargo test --all-targets
```
This builds the editor and CLI. The media backend still requires the bundled FFmpeg executables. Linux native SDK build is documented in README. Windows and macOS pinned FFmpeg SDK and distributable media/font packaging are separate outstanding tasks. The platform CI compiles the desktop and tests the shared core on all three OSes; it does not yet prove media integration on Windows/macOS or physical GPU acceleration.

## Browser build
```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-pack --locked
wasm-pack build --target web --out-dir web/pkg --no-default-features --features web
python3 -m http.server 8080
```
Open http://localhost:8080/web/. Deploy static web files and pkg/ under HTTPS for WebGPU. No server is required for local preview. The browser uses File objects and object URLs; opening a JSON project requires relinking media by asset ID. Media sources are read only; no upload or remote fetching. Imported font bytes are stored in memory and matched by SHA-256; persistent IndexedDB font/media-handle storage is future work. Browser decoding uses HTML media elements and may differ in exact seek behavior from native FFmpeg. Supported codecs depend on browser. Browser export currently saves a composed PNG; full video/audio export, WebCodecs integration, FFmpeg WASM fallback, persistent project storage and audio playback remain outstanding. No browser server-side processing is implied.

## CI
Windows, Linux and macOS build checks, WASM compilation and Chromium local-image preview / transactional editing / CPU pixel smoke tests. Real physical GPU, DX12, Metal and WebGPU performance/correctness validation remains required. Browser UI is a separate thin host, not a fork of the project model.
