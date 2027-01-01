#!/usr/bin/env bash
set -euo pipefail
# Each deployment gets a distinct URL for its complete module graph, including
# WASM, dynamic imports and FFmpeg. Never mix new HTML with cached old JS.
build="${GITHUB_SHA:-$(git rev-parse HEAD)}"
[[ "$build" =~ ^[a-fA-F0-9]{40}$ ]] || { echo "Invalid build ID"; exit 1; }
mkdir -p dist
rm -rf dist/web
root="dist/web"
assets="assets/$build"
mkdir -p "$root/$assets"
cp web/*.js web/style.css "$root/$assets/"
cp -a web/type web/pkg web/roto-runtime web/ffmpeg-runtime "$root/$assets/"
cp web/mp4-mux.js.LEGAL.txt "$root/$assets/" 2>/dev/null || true
cp web/node_modules/mediabunny/LICENSE "$root/$assets/mediabunny-LICENSE"
rm -f "$root/$assets/pkg/.gitignore"
# Retain the same document URL/origin so IndexedDB projects survive upgrades.
for entry in index.html tools.html; do
sed -e "s|href=\"style.css\"|href=\"$assets/style.css\"|" \
    -e "s|src=\"app.js\"|src=\"$assets/app.js\"|" \
    -e "s|<title>Video Editor</title>|<title>Video Editor</title><meta name=\"editor-build\" content=\"$build\">|" \
    "web/$entry" > "$root/$entry"
done
touch "$root/.nojekyll"
cp -a fonts "$root/font-notices"
find "$root/font-notices" -type f \( -iname '*.otf' -o -iname '*.ttf' \) -delete
printf '{"commit":"%s"}\n' "$build" > "$root/build.json"
rm -f dist/video-editor-web.zip dist/video-editor-web.zip.sha256
(cd "$root"; zip -q -r ../video-editor-web.zip .)
(cd dist; sha256sum video-editor-web.zip > video-editor-web.zip.sha256)
