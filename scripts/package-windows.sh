#!/usr/bin/env bash
set -euo pipefail
root="$(pwd)"
release="${VE_RELEASE_DIR:?Set VE_RELEASE_DIR}"
sdk="$root/target/ffmpeg-sdk"
work="$(mktemp -d "$root/target/bundle.XXXXXX")"
trap 'rm -rf "$work"' EXIT
dist="$work/runtime"
mkdir -p "$dist/media" "$dist/licenses" "$root/dist"
gcc -O2 -shared -Wl,--export-all-symbols -o "$dist/ve_media.dll" native/media.c \
    $(pkg-config --cflags --libs libavformat libavcodec libswscale libswresample libavutil)
cp "$release/media/"{ffmpeg,ffprobe}.exe "$dist/media/"
cp "$sdk/bin/"*.dll "$dist/"
cp fonts/bundled/README.md "$dist/licenses/fonts.md"
cp docs/distribution.md "$dist/licenses/distribution.md"
cp "$sdk"/COPYING* "$dist/licenses/"
# Recursively resolve MinGW runtime dependencies using PE import tables.
python3 - "$dist" "$MINGW_PREFIX" <<'PY'
import os,sys,subprocess,pathlib,shutil,re
dist=pathlib.Path(sys.argv[1])
prefix=pathlib.Path(sys.argv[2])
locations={p.name.lower():p for p in (prefix/'bin').glob('*.dll')}
queue=list(dist.glob('*.exe'))+list(dist.glob('*.dll'))+list((dist/'media').glob('*.exe'))
seen=set()
while queue:
    file=queue.pop()
    if file in seen: continue
    seen.add(file)
    result=subprocess.check_output(['objdump','-p',str(file)],text=True,errors='replace')
    for name in re.findall(r'DLL Name:\s*(\S+)',result,re.I):
        key=name.lower()
        if key not in locations: continue
        target=file.parent/name
        if not target.exists():
            shutil.copy2(locations[key],target)
            queue.append(target)
            try:
                package=subprocess.check_output(['pacman','-Qoq',str(locations[key])],text=True).strip()
                licenses=prefix/'share'/'licenses'
                for candidate in (licenses/package,licenses/package.removeprefix('mingw-w64-x86_64-')):
                    if candidate.is_dir(): shutil.copytree(candidate,dist/'licenses'/package,dirs_exist_ok=True)
            except Exception: pass
PY
# Guard against accidentally pulling the old subtitle/GUI runtime back in.
if compgen -G "$dist/media/libass-*.dll" >/dev/null; then
  echo "Unexpected libass dependency in Windows media tools" >&2
  exit 1
fi
printf 'DLLs in editor and media directories: '
find "$dist" -iname '*.dll' | wc -l
python3 scripts/bundle-runtime.py "$dist" "$work/embedded"
export VE_BUNDLE_DIR="$(cygpath -m "$work/embedded")"
cargo build --locked --release --features native-media,desktop --bin video-editor
unset VE_BUNDLE_DIR
mkdir "$work/isolated"
cp "$release/video-editor.exe" "$work/isolated/"
cd "$work/isolated"
# Test the exact single-file distribution with no SDK, MinGW or helper files on PATH.
export LOCALAPPDATA="$(cygpath -m "$work/Local App Data")"
export PATH="/usr/bin:/c/Windows/System32:/c/Windows"
python3 - <<'PY'
from pathlib import Path
import os, subprocess

def editor(*args):
    result = subprocess.run(["./video-editor.exe", *args], stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, timeout=90)
    if result.returncode:
        raise SystemExit(f"{args} failed {result.returncode}: {result.stderr.decode(errors='replace')}")
    return result.stdout

assert editor("font-list").strip(), "Missing CLI output"
runtime, = Path("../Local App Data/VideoEditor/runtime").iterdir()
media = runtime / "media"
subprocess.run([str(media / "ffmpeg.exe"), "-v", "error", "-n", "-f", "lavfi",
                "-i", "testsrc2=size=160x90:rate=30", "-f", "lavfi", "-i", "sine=sample_rate=48000",
                "-t", "1", "-c:v", "libx264", "-c:a", "aac", "sample.mp4"], check=True)
(media / "ffprobe.exe").write_bytes(b"corrupt")
editor("media-info", "sample.mp4")
assert (media / "ffprobe.exe").stat().st_size > 1024
editor("new", "sample.json", "--width", "160", "--height", "90", "--seconds", "1")
editor("import", "sample.json", "source", "sample.mp4")
editor("add-clip", "sample.json", "clip", "source", "--duration", "240000")
editor("render", "sample.json", "output.mp4", "--acceleration", "cpu")
assert Path("output.mp4").stat().st_size > 0
PY
cd "$root/dist"
python3 - "$work/isolated/video-editor.exe" <<'PY'
import hashlib, pathlib, os, sys, zipfile
p=pathlib.Path('video-editor-windows-x86_64.zip')
with zipfile.ZipFile(p, 'w', zipfile.ZIP_DEFLATED) as out:
    out.write(sys.argv[1], 'video-editor.exe')
    out.comment = os.environ.get('GITHUB_SHA','local').encode()
pathlib.Path(p.name+'.sha256').write_text(hashlib.sha256(p.read_bytes()).hexdigest()+'  '+p.name+'\n')
PY
