#!/usr/bin/env bash
set -euo pipefail
version=9.1
dest="$(mkdir -p "${1:-target/release/media}" && cd "${1:-target/release/media}" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl --fail --location --retry 3 "https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" -o "$work/ffmpeg.tar.xz"
tar -xf "$work/ffmpeg.tar.xz" -C "$work"
cd "$work/ffmpeg-$version"
hw=()
case "$(uname -s)" in
  Darwin*) hw+=(--enable-videotoolbox);;
  MINGW*|MSYS*|UCRT*) hw+=(--target-os=mingw32 --arch=x86_64 --cc=gcc --enable-d3d11va --enable-dxva2);;
esac
if pkg-config --exists libva libva-drm; then hw+=(--enable-vaapi); fi
if pkg-config --exists ffnvcodec; then hw+=(--enable-ffnvcodec --enable-nvenc); fi
./configure "${hw[@]}" --disable-doc --disable-ffplay --enable-gpl --enable-libx264 --enable-libass --disable-debug --disable-shared --enable-static
jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || sysctl -n hw.logicalcpu 2>/dev/null || echo 2)"
make -j "$jobs"
suffix=""
case "$(uname -s)" in MINGW*|MSYS*|UCRT*) suffix=".exe";; esac
install -m 755 "ffmpeg$suffix" "ffprobe$suffix" "$dest/"
cp COPYING.GPLv2 COPYING.GPLv3 COPYING.LGPLv2.1 COPYING.LGPLv3 "$dest/"
"$dest/ffmpeg$suffix" -version
