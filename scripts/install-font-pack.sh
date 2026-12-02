#!/usr/bin/env bash
set -euo pipefail
bin="${1:-target/release/video-editor}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
curl --fail --location --retry 3 https://github.com/notofonts/latin-greek-cyrillic/releases/download/NotoSans-v2.015/NotoSans-v2.015.zip -o "$work/fonts.zip"
unzip -q "$work/fonts.zip" -d "$work"
font="$(find "$work" -type f -name NotoSans-Regular.ttf -print -quit)"
test -n "$font"
id="$("$bin" font-import "$font" | python3 -c 'import json,sys;print(json.load(sys.stdin)["id"])')"
"$bin" font-default "$id"
license="$(find "$work" -type f -iname 'OFL.txt' -print -quit)"
test -n "$license"
cp "$license" "$(dirname "$bin")/fonts/NotoSans-OFL.txt"
"$bin" font-shape "$id" "Hello world" | python3 -c 'import json,sys; a=json.load(sys.stdin); assert a and all(g["id"] for g in a)'
