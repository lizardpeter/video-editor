#!/usr/bin/env bash
set -euo pipefail
mkdir -p dist/web
cp web/*.js web/index.html web/style.css dist/web/
cp -a web/pkg dist/web/
cp -a web/ffmpeg-runtime dist/web/
cp web/mp4-mux.js.LEGAL.txt dist/web/ 2>/dev/null || true
cp web/node_modules/mediabunny/LICENSE dist/web/mediabunny-LICENSE
# wasm-pack creates an ignore file; not needed in deployed assets.
rm -f dist/web/pkg/.gitignore
touch dist/web/.nojekyll
cp -a fonts dist/web/font-notices
# The actual fonts are already embedded in WASM; keep notices only.
find dist/web/font-notices -type f \( -iname '*.otf' -o -iname '*.ttf' \) -delete
printf '{"commit":"%s"}\n' "${GITHUB_SHA:-local}" > dist/web/build.json
(cd dist/web; zip -q -r ../video-editor-web.zip .)
(cd dist; sha256sum video-editor-web.zip > video-editor-web.zip.sha256)
