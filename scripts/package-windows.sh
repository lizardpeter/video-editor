#!/usr/bin/env bash
set -euo pipefail
root="$(pwd)"
release="${VE_RELEASE_DIR:?Set VE_RELEASE_DIR}"
sdk="$root/target/ffmpeg-sdk"
dist="$root/dist/video-editor-windows-x86_64"
mkdir -p "$dist/media" "$dist/fonts" "$dist/licenses"
cp "$release/video-editor.exe" "$release/video-editor-gui.exe" "$dist/"
cp -a "$release/media/." "$dist/media/"
cp "$sdk/bin/"*.dll "$dist/"
cp -a fonts/. "$dist/fonts/"
cp -a presets "$dist/"
cp docs/fonts.md "$dist/fonts/USAGE.md"
cp docs/distribution.md "$dist/README.md"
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
# Test after removing SDK and MinGW dependency directories from PATH.
# The bundled executables must resolve their DLLs relative to themselves.
export PATH="/usr/bin:/c/Windows/System32:/c/Windows"
"$dist/video-editor.exe" font-list > "$dist/font-catalog.json"
"$dist/video-editor.exe" acceleration-info --acceleration cpu > "$dist/backend.json"
"$dist/media/ffmpeg.exe" -version > "$dist/ffmpeg-version.txt"
"$dist/media/ffmpeg.exe" -v error -n -f lavfi -i testsrc2=size=160x90:rate=30 -f lavfi -i sine=sample_rate=48000 -t 1 -c:v libx264 -c:a aac "$root/dist/package-test.mp4"
"$dist/video-editor.exe" media-info "$root/dist/package-test.mp4"
"$dist/video-editor.exe" new "$root/dist/package-test.json" --width 160 --height 90 --seconds 1
"$dist/video-editor.exe" import "$root/dist/package-test.json" source "$root/dist/package-test.mp4"
"$dist/video-editor.exe" add-clip "$root/dist/package-test.json" clip source --duration 240000
"$dist/video-editor.exe" render "$root/dist/package-test.json" "$root/dist/package-output.mp4" --acceleration cpu
test -s "$root/dist/package-output.mp4"
rm "$root/dist/package-test.mp4" "$root/dist/package-test.json" "$root/dist/package-output.mp4"
printf '%s\n' "${GITHUB_SHA:-local}" > "$dist/BUILD-COMMIT"
cd "$root/dist"
python3 - <<'PY'
import shutil,hashlib,pathlib
p=pathlib.Path(shutil.make_archive('video-editor-windows-x86_64','zip',root_dir='.',base_dir='video-editor-windows-x86_64'))
pathlib.Path(p.name+'.sha256').write_text(hashlib.sha256(p.read_bytes()).hexdigest()+'  '+p.name+'\n')
PY
