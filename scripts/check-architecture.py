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
require("src/desktop.rs", "video_editor::workspace::run()")
require("src/workspace/mod.rs", "impl eframe::App for Editor")
require("src/workspace/mod.rs", "self.open_paint(ctx,")
require("src/workspace/browser.rs", "Editor::new(")
require("web/index.html", '<canvas id="editor"')
require("web/app.js", 'await start_workspace($("editor"))')
for name in ("native.rs", "browser.rs"):
    source = (workspace / name).read_text()
    if re.search(r'\begui::(?:Ui|Button|Slider|CentralPanel|SidePanel|Window)\b|impl\s+eframe::App', source):
        raise SystemExit(f"Move widgets from {name} into the shared workspace")
for name in ("paint.rs", "widgets.rs", "surface.rs", "templates.rs", "bin.rs", "performance.rs"):
    if "#[cfg(" in (workspace / name).read_text():
        raise SystemExit(f"Keep {name} portable and handle platform I/O in adapters")
print("Shared workspace entry points and controls passed")
