#!/usr/bin/env bash
set -euo pipefail
# Native builds need only an rlib. Produce a cdylib solely for wasm-bindgen.
cargo rustc -p video-editor --release --lib --target wasm32-unknown-unknown --no-default-features --features web --crate-type cdylib
version="$(python3 - <<'PY'
import tomllib
with open("Cargo.lock","rb") as f: lock=tomllib.load(f)
versions=[p["version"] for p in lock["package"] if p["name"]=="wasm-bindgen"]
assert len(versions)==1,versions
print(versions[0])
PY
)"
if ! command -v wasm-bindgen >/dev/null || [[ "$(wasm-bindgen --version)" != "wasm-bindgen $version" ]]; then
  cargo install wasm-bindgen-cli --version "$version" --locked --force
fi
mkdir -p web/pkg
wasm-bindgen --target web --out-dir web/pkg --out-name video_editor target/wasm32-unknown-unknown/release/video_editor.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --enable-bulk-memory --enable-sign-ext --enable-mutable-globals --enable-nontrapping-float-to-int --enable-reference-types --enable-multivalue web/pkg/video_editor_bg.wasm -o web/pkg/video_editor_bg.optimized.wasm && mv web/pkg/video_editor_bg.optimized.wasm web/pkg/video_editor_bg.wasm || rm -f web/pkg/video_editor_bg.optimized.wasm
fi
