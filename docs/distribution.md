# Download and run the editor

The Build downloadable editor workflow creates x86-64 Windows ZIP, Linux tar.gz and a static WebAssembly ZIP. Every archive contains a BUILD-COMMIT or build.json marker and has a companion SHA-256 checksum. No installer required.

## Windows
Extract the ZIP and start video-editor-gui.exe. The video-editor.exe is the agent CLI. Keep the DLLs and media/ folder beside them. Do not move the EXE by itself. No system FFmpeg or font installation needed. Windows GPU drivers are required for GPU preview. The package is unsigned; Windows may display a SmartScreen warning.

For a UCRT64 build, use the stable-x86_64-pc-windows-gnu Rust host and target together, with GCC and windres on PATH. GPUI compiles its application manifest in a host build script. An MSVC host with a GNU target can emit an incompatible resource. A pure MSVC build can use the MSVC host and target together.

## Linux
Extract the tar.gz and start ./video-editor-gui. The CLI is ./video-editor. Keep the media/ folder alongside them. Built on Ubuntu 24.04 x86-64; the host needs compatible glibc, graphics/display libraries and GPU drivers. This is a portable directory, not an AppImage. No system FFmpeg installation needed.

## Web
Extract video-editor-web.zip into a static web server directory; serve over HTTPS or localhost. The WebAssembly bundle embeds repository fonts automatically, with WebGPU and WASM CPU fallback. Media files stay local. The GitHub Pages deployment job publishes the exact web artifact when GitHub Pages is enabled for GitHub Actions. Repository administrators may need to select Settings > Pages > Build and deployment > Source > GitHub Actions once.

## Third-party dependencies
The bundled FFmpeg SDK is FFmpeg 9.1, built as shared LGPL libraries. The separate FFmpeg tools are built with GPL libx264 support. Windows helpers omit the external libass subtitle filter and automatic dependency discovery. Editor titles and captions use the shared Rust renderer. Keep the native FFmpeg runtime next to the GUI and the helper runtime inside media/. License notices are included where available. Build scripts and versions are in this repository; upstream source is at https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz, https://code.videolan.org/videolan/x264 and https://github.com/libass/libass. These CI artifacts are development builds; complete release-grade third-party source/license inventory and redistribution review remain outstanding. Repository-provided fonts retain their own notices.

The web distribution and Pages deployment now run independently in [Build and deploy web editor](https://github.com/lizardpeter/video-editor/actions/workflows/web-deploy.yml). Windows and Linux compilation cannot block retrying a failed deployment. Pages must use GitHub Actions as its source; the workflow does not attempt to modify repository settings.

Native desktop audio preview uses the operating system's default audio output device. Linux requires its normal ALSA runtime library (libasound); it is not bundled. On Windows and macOS the native OS audio APIs are used. Actual output-device testing requires a machine with sound hardware.
