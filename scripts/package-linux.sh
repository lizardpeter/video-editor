#!/usr/bin/env bash
set -euo pipefail
root="$(pwd)"
dist="$root/dist/video-editor-linux-x86_64"
sdk="$root/target/ffmpeg-sdk"
release="$root/target/release"
mkdir -p "$dist/media/lib" "$dist/fonts"
cp "$release/video-editor" "$release/video-editor-gui" "$dist/"
cp -a "$release/media/." "$dist/media/"
cp -a "$sdk/lib/"*.so* "$dist/media/lib/"
cp -a fonts/. "$dist/fonts/"
cp -a presets "$dist/"
cp docs/fonts.md "$dist/fonts/USAGE.md"
cp docs/distribution.md "$dist/README.md"
mkdir -p "$dist/licenses"
cp "$sdk"/COPYING* "$dist/licenses/"
# Bundle non-system codec dependencies. Leave glibc, GPU drivers, display
# server and device libraries supplied by the operating system.
export LD_LIBRARY_PATH="$dist/media/lib"
for file in "$dist/media/ffmpeg" "$dist/media/ffprobe" "$dist/media/lib/"*.so*; do
  test -L "$file" && continue
  while read -r lib; do
    name="$(basename "$lib")"
    case "$name" in
      libc.so*|libm.so*|libpthread.so*|libdl.so*|librt.so*|ld-linux*|libgcc_s.so*|libstdc++.so*|libX*|libxcb*|libwayland*|libGL*|libEGL*|libvulkan*|libdrm*|libva*|libudev*|libasound*) continue;;
    esac
    if [[ "$lib" != "$dist/media/lib/"* ]] && [[ ! -e "$dist/media/lib/$name" ]]; then
      cp -L "$lib" "$dist/media/lib/$name"
      pkg="$(dpkg-query -S "$lib" 2>/dev/null | head -n1 | cut -d: -f1 || true)"
      if [[ -n "$pkg" && -f "/usr/share/doc/$pkg/copyright" ]]; then cp "/usr/share/doc/$pkg/copyright" "$dist/licenses/$pkg.txt"; fi
    fi
  done < <(ldd "$file" | awk '/=> \// {print $3}')
done
for f in "$dist/media/lib/"*.so*; do
  test -L "$f" && continue
  patchelf --set-rpath '$ORIGIN' "$f"
done
for f in "$dist/media/ffmpeg" "$dist/media/ffprobe"; do patchelf --set-rpath '$ORIGIN/lib' "$f"; done
for f in "$dist/video-editor" "$dist/video-editor-gui"; do patchelf --set-rpath '$ORIGIN/media/lib' "$f"; done
unset LD_LIBRARY_PATH
# Validate without the build SDK on the library search path.
"$dist/video-editor" font-list > "$dist/font-catalog.json"
"$dist/video-editor" acceleration-info --acceleration cpu > "$dist/backend.json"
"$dist/media/ffmpeg" -version > "$dist/ffmpeg-version.txt"
"$dist/media/ffmpeg" -v error -n -f lavfi -i testsrc2=size=160x90:rate=30 -f lavfi -i sine=sample_rate=48000 -t 1 -c:v libx264 -c:a aac "$root/dist/package-test.mp4"
"$dist/video-editor" media-info "$root/dist/package-test.mp4"
"$dist/video-editor" new "$root/dist/package-test.json" --width 160 --height 90 --seconds 1
"$dist/video-editor" import "$root/dist/package-test.json" source "$root/dist/package-test.mp4"
"$dist/video-editor" add-clip "$root/dist/package-test.json" clip source --duration 240000
"$dist/video-editor" render "$root/dist/package-test.json" "$root/dist/package-output.mp4" --acceleration cpu
test -s "$root/dist/package-output.mp4"
rm "$root/dist/package-test.mp4" "$root/dist/package-test.json" "$root/dist/package-output.mp4"
printf '%s\n' "${GITHUB_SHA:-local}" > "$dist/BUILD-COMMIT"
(cd "$root/dist"; tar -czf video-editor-linux-x86_64.tar.gz video-editor-linux-x86_64; sha256sum video-editor-linux-x86_64.tar.gz > video-editor-linux-x86_64.tar.gz.sha256)
