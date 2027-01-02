"""Check workspace boundaries, including optional and target-specific dependencies."""
import json
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parents[1]
rules = {
    "editor-base": set(),
    "editor-core": {"editor-base"},
    "editor-interface": {"editor-core"},
    "video-editor": {"editor-core", "editor-interface"},
}
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=root))
packages = {p["name"]: p for p in meta["packages"] if p["id"] in meta["workspace_members"]}
if packages.keys() != rules.keys():
    raise SystemExit("Register each workspace package in scripts/check-architecture.py")
# Portable crates should build without windowing, driver, CLI or codec SDKs.
portable = {"anyhow", "serde", "serde_json", "image", "flate2", "sha2", "ttf-parser",
            "rustybuzz", "fontdue", "jxl-oxide", "rayon", "tempfile"}
for name, pkg in packages.items():
    local = set()
    for dep in pkg["dependencies"]:
        key = dep["name"]
        if dep.get("path"):
            local.add(key)
            if key not in rules[name] or Path(dep["path"]).resolve() != Path(packages[key]["manifest_path"]).parent.resolve():
                raise SystemExit(f"{name} cannot depend on {key}")
        elif name != "video-editor" and key not in portable:
            raise SystemExit(f"Review platform dependency {name} -> {key}")
    if local != rules[name]:
        raise SystemExit(f"Update the dependency contract for {name}")
print("Shared package boundaries passed")

# Every shipped interactive target boots the same app. Keep adapter modules
# limited to platform services so a new control reaches both by default.
import re
workspace = root / "src/workspace"
def require(path, fragment):
    if fragment not in (root / path).read_text():
        raise SystemExit(f"{path} must use {fragment!r}")
require("src/main.rs", "video_editor::workspace::run()")
if [t["name"] for t in packages["video-editor"]["targets"] if "bin" in t["kind"]] != ["video-editor"]:
    raise SystemExit("Keep GUI and CLI in one editor executable")
require("src/workspace/view.rs", "impl Render for Workspace")
require("src/workspace/view.rs", "gpui_platform::application()")
require("src/workspace/browser.rs", "gpui_platform::single_threaded_web()")
for file in workspace.glob("*.rs"):
    if re.search(r"\b(?:egui|eframe)\b", file.read_text()):
        raise SystemExit(f"Use GPUI in {file}")
for pkg in packages.values():
    if any(dep["name"] in ("egui","eframe") for dep in pkg["dependencies"]):
        raise SystemExit("Retired UI dependency")
import tomllib
lock = root / "Cargo.lock"
if lock.exists():
    locked = tomllib.loads(lock.read_text())["package"]
    # The D3D12 backend passes COM types between these crates.
    bindings = {p["name"]: {dep for dep in p["dependencies"] if dep.split()[0] == "windows"}
                for p in locked if p["name"] in ("wgpu-hal", "gpu-allocator")}
    if bindings.get("wgpu-hal") != bindings.get("gpu-allocator"):
        raise SystemExit("wgpu-hal and gpu-allocator need matching Windows bindings")
    for p in locked:
        if p["name"] in ("eframe", "egui") or (p["name"] == "wgpu" and not p["version"].startswith("31.")):
            raise SystemExit(f'Unexpected graphics dependency {p["name"]} {p["version"]}')
require("src/workspace/mod.rs", "self.open_paint(ctx,")
require("src/workspace/browser.rs", "Editor::new(")
require("web/app.js", 'surface.id="editor"')
require("web/app.js", 'await start_workspace()')
for name in ("native.rs", "browser.rs"):
    source = (workspace / name).read_text()
    if re.search(r'\b(?:div|row|column|canvas|button)\(|impl\s+Render\s+for', source):
        raise SystemExit(f"Move widgets from {name} into the shared workspace")
for name in ("form.rs", "timeline.rs", "paint.rs", "widgets.rs", "surface.rs", "templates.rs", "bin.rs", "performance.rs", "source.rs", "waveform.rs"):
    if "#[cfg(" in (workspace / name).read_text().replace("#[cfg(test)]", ""):
        raise SystemExit(f"Keep {name} portable and handle platform I/O in adapters")
print("Shared workspace entry points and controls passed")
