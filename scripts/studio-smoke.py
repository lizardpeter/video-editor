"""Run with a packaged native CLI and its adjacent media tools."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

cli = Path(sys.argv[1]).resolve()
ffmpeg = cli.parent / "media" / ("ffmpeg" + cli.suffix)
with tempfile.TemporaryDirectory() as directory:
    def run(*command):
        result = subprocess.run(command, cwd=directory, check=True, stdout=subprocess.PIPE)
        return json.loads(result.stdout) if result.stdout else None

    inputs = []
    for color in ["white", "blue", "yellow"]:
        inputs.extend(["-f", "lavfi", "-i", f"color={color}:s=320x240:d=1:r=30"])
    run(ffmpeg, "-v", "error", *inputs, "-f", "lavfi", "-i", "anullsrc=r=48000",
        "-filter_complex", "[0:v][1:v][2:v]concat=n=3:v=1:a=0[v]", "-map", "[v]",
        "-map", "3:a", "-t", "3", "-c:v", "libx264", "cuts.mp4")
    project = Path(directory) / "edit.json"
    report = run(cli, "reconstruct", "cuts.mp4", project)
    assert report["shots"] == 3
    data = json.loads(project.read_text())
    assert [m["tick"] for m in data["markers"]] == [240000, 480000]
    assert len(data["clips"]) == 4
    assert not run(cli, "draft", project, "one.mp4", "--edge", "180")["render_hit"]
    assert run(cli, "draft", project, "two.mp4", "--edge", "180")["render_hit"]
    assert (project.parent / "one.mp4").read_bytes() == (project.parent / "two.mp4").read_bytes()
    result = run(cli, "review", project, "two.mp4")
    assert result["frame_count_matches"] and len(result["holds_near_edits"]) == 2
    run(cli, "library-add", "vault", project, "--name", "cuts", "--kind", "project")
    run(cli, "library-find", "vault", "cuts", "--restore", "saved.json")
    assert project.read_bytes() == (project.parent / "saved.json").read_bytes()
    # Native SDK builds disable automatic dependency detection, including zlib.
    # Exercise the alpha format emitted by the optional title and vision tools.
    run(ffmpeg, "-v", "error", "-f", "lavfi", "-i", "color=red@0.5:s=64x64:d=0.2,format=argb",
        "-c:v", "qtrle", "-pix_fmt", "argb", "alpha.mov")
    frame = run(cli, "decode-frame", "alpha.mov", "alpha.ppm", "--frame", "1")
    assert frame["width"] == 64 and frame["height"] == 64
