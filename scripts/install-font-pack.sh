#!/usr/bin/env bash
set -euo pipefail
bin="${1:-target/release/video-editor}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl --fail --location --retry 3 https://github.com/notofonts/latin-greek-cyrillic/releases/download/NotoSans-v2.015/NotoSans-v2.015.zip -o "$work/fonts.zip"
unzip -q "$work/fonts.zip" -d "$work"
font="$(find "$work" -type f -name NotoSans-Regular.ttf -print -quit)"
test -n "$font"
mkdir -p "$(dirname "$bin")/fonts"
cp "$font" "$(dirname "$bin")/fonts/NotoSans-Regular.ttf"
id="$(python3 -c 'import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "$font")"
"$bin" font-default "$id"
license="$(find "$work" -type f -iname 'OFL.txt' -print -quit)"
test -n "$license"
cp "$license" "$(dirname "$bin")/fonts/NotoSans-OFL.txt"
"$bin" font-shape "$id" "Hello world" | python3 -c 'import json,sys; a=json.load(sys.stdin); assert a and all(g["id"] for g in a)'
