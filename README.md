# Video Editor

Native Rust video editor for humans and AI agents. Read-only media references, non-destructive versioned JSON projects, atomic edit batches, deterministic timeline and animation curves, native desktop timeline/inspector, still-frame preview and MP4 render.

## Build (Linux development)
Install Rust, C build tools, nasm, pkg-config, libx264-dev, libass-dev, and X11/Wayland development libraries.

```sh
cargo build --release --features desktop
bash scripts/build-ffmpeg.sh target/release/media
target/release/video-editor-gui project.json
```

The initial backend uses application-local FFmpeg 9.1 and ffprobe executables, not PATH. Native libav linking is the next step. The desktop uses wgpu; a dedicated Vulkan video compositor, real-time playback, CSS/Three.js rendering, and TTS integration remain planned. Release packaging must include external library dependencies and appropriate GPL source/license notices.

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
