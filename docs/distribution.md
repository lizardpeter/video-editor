# Download and run the editor

The Build downloadable editor workflow creates x86-64 Windows ZIP, Linux tar.gz and a static WebAssembly ZIP. The Windows ZIP records the commit in its archive comment. Other builds have a BUILD-COMMIT or build.json marker. CI generates SHA-256 checksums. No installer required.

## Windows
Extract **video-editor.exe** anywhere and double-click it. Drop a project JSON onto the EXE to open a specific project. For automation, call the same executable with a command such as `video-editor.exe render project.json out.mp4`. Windows treats this as a graphical app, so use a waiting subprocess or `Start-Process -Wait` in scripts.

On first launch, the editor unpacks its media libraries, FFmpeg tools and notices under `%LOCALAPPDATA%\VideoEditor\runtime\<content hash>`. The editor checks file hashes on launch and repairs missing or corrupt files. You can delete this cache when the editor is closed. No admin rights, launcher or system FFmpeg installation required. Windows GPU drivers are required for GPU preview. The package is unsigned and Windows may display a SmartScreen warning.

For a UCRT64 build, use the stable-x86_64-pc-windows-gnu Rust host and target together, with GCC and windres on PATH. GPUI compiles its application manifest in a host build script. An MSVC host with a GNU target can emit an incompatible resource. A pure MSVC build can use the MSVC host and target together.

## Linux
Extract the tar.gz and start ./video-editor. The same executable accepts CLI commands. Keep the media/ folder alongside them. Built on Ubuntu 24.04 x86-64; the host needs compatible glibc, graphics/display libraries and GPU drivers. This is a portable directory, not an AppImage. No system FFmpeg installation needed.

## Web
Extract video-editor-web.zip into a static web server directory; serve over HTTPS or localhost. The WebAssembly bundle embeds repository fonts automatically, with WebGPU and WASM CPU fallback. Media files stay local. The GitHub Pages deployment job publishes the exact web artifact when GitHub Pages is enabled for GitHub Actions. Repository administrators may need to select Settings > Pages > Build and deployment > Source > GitHub Actions once.

## Third-party dependencies
The bundled FFmpeg SDK is FFmpeg 9.1, built as shared LGPL libraries. The separate FFmpeg tools are built with GPL libx264 support. Windows helpers omit the external libass subtitle filter and automatic dependency discovery. Editor titles and captions use the shared Rust renderer. The Windows build bundles the native decoder and the helper runtime separately. License notices are included where available. Build scripts and versions are in this repository; upstream source is at https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz, https://code.videolan.org/videolan/x264 and https://github.com/libass/libass. These CI artifacts are development builds; complete release-grade third-party source/license inventory and redistribution review remain outstanding. Repository-provided fonts retain their own notices.

The web distribution and Pages deployment now run independently in [Build and deploy web editor](https://github.com/lizardpeter/video-editor/actions/workflows/web-deploy.yml). Windows and Linux compilation cannot block retrying a failed deployment. Pages must use GitHub Actions as its source; the workflow does not attempt to modify repository settings.

Native desktop audio preview uses the operating system's default audio output device. Linux requires its normal ALSA runtime library (libasound); it is not bundled. On Windows and macOS the native OS audio APIs are used. Actual output-device testing requires a machine with sound hardware.
