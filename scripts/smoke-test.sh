#!/usr/bin/env bash
set -euo pipefail
bin="$(pwd)/target/release/video-editor"
ff="$(pwd)/target/release/media/ffmpeg"
probe="$(pwd)/target/release/media/ffprobe"
"$ff" -version | head -n 1 | grep 'ffmpeg version 9\.1'
bash scripts/install-font-pack.sh "$bin"
mkdir -p smoke-output
cd smoke-output
"$ff" -v error -n -f lavfi -i testsrc2=size=320x180:rate=30 -f lavfi -i sine=frequency=440:sample_rate=48000 -t 2 -c:v libx264 -c:a aac input.mp4
sha256sum input.mp4 > input.sha256
"$bin" new project.json --width 320 --height 180 --seconds 2
"$bin" import project.json footage input.mp4
"$bin" add-clip project.json clip footage --duration 480000
cat > edits.json <<'JSON'
[{"op":"add_caption","caption":{"id":"caption","words":[{"text":"Hello","start":0,"end":240000},{"text":"world","start":240000,"end":480000}]}}]
JSON
"$bin" apply project.json edits.json
"$bin" validate project.json
"$bin" preview project.json preview.png --frame 15
"$bin" render project.json output.mp4
"$probe" -v error -show_streams -show_format -of json output.mp4 > probe.json
test -s preview.png
test -s output.mp4
python3 - <<'PY'
import json
p=json.load(open('probe.json'))
assert {s['codec_type'] for s in p['streams']} >= {'video','audio'}
assert abs(float(p['format']['duration'])-2)<0.1
PY
sha256sum -c input.sha256
if "$bin" render project.json input.mp4; then echo "Unexpected source overwrite" >&2; exit 1; fi
sha256sum -c input.sha256
