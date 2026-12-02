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
if pkg-config --exists libva libva-drm; then hw+=(--enable-vaapi); fi
if pkg-config --exists ffnvcodec; then hw+=(--enable-ffnvcodec --enable-nvenc); fi
./configure "${hw[@]}" --disable-doc --disable-ffplay --enable-gpl --enable-libx264 --enable-libass --disable-debug --disable-shared --enable-static
make -j "$(getconf _NPROCESSORS_ONLN)"
install -m 755 ffmpeg ffprobe "$dest/"
cp COPYING.GPLv2 COPYING.GPLv3 COPYING.LGPLv2.1 COPYING.LGPLv3 "$dest/"
"$dest/ffmpeg" -version
