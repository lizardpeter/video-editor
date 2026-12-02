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

Caption timings can come from TTS or forced alignment. Reference rendering uses centisecond ASS timings and linear/hold position curves only. CSS Bézier and spring curve evaluation are available in the core.
