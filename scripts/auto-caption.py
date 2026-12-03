#!/usr/bin/env python3
"""Optional local ASR bridge. Transcribe the *edited timeline* audio, not raw clips."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import tempfile

TICKS = 240_000


def normalize(segments, duration):
    """Preserve text and report any repairs needed to produce disjoint word times."""
    words, repairs = [], 0
    for segment in segments:
        for word in segment.words or []:
            text = word.word.strip()
            if not text:
                continue
            if not math.isfinite(word.start) or not math.isfinite(word.end):
                raise ValueError(f"Non-finite timestamp for {text!r}")
            original_start = round(word.start * TICKS)
            original_end = round(word.end * TICKS)
            start = max(0, words[-1]["end"] if words else 0, original_start)
            end = min(duration, max(start + 1, original_end))
            if start >= duration or end <= start:
                raise ValueError(f"Cannot fit timestamp for {text!r} in project")
            if (start, end) != (original_start, original_end):
                repairs += 1
            words.append({"text": text, "start": start, "end": end})
    return words, repairs


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("editor", type=Path, help="Native-media video-editor executable")
    parser.add_argument("project", type=Path)
    parser.add_argument("transcript", type=Path, help="New JSON file; never overwritten")
    parser.add_argument("--model", default="large-v3")
    parser.add_argument("--device", choices=["auto", "cpu", "cuda"], default="auto")
    parser.add_argument("--language", default=None)
    parser.add_argument("--words-per-caption", type=int, default=3)
    parser.add_argument("--font-id")
    parser.add_argument("--options", type=Path, help="Caption grouping/style JSON")
    parser.add_argument("--transcribe-only", action="store_true")
    args = parser.parse_args()
    if args.transcript.exists():
        parser.error("Transcript already exists")
    if not 1 <= args.words_per_caption <= 32:
        parser.error("Words per caption must be 1..32")
    from faster_whisper import WhisperModel
    editor, project = args.editor.resolve(), args.project.resolve()
    duration = json.loads(project.read_text(encoding="utf-8"))["duration"]
    with tempfile.TemporaryDirectory(prefix="editor-asr-") as directory:
        audio = Path(directory) / "timeline.wav"
        subprocess.run([str(editor), "mix-audio", str(project), str(audio)], check=True)
        device = args.device
        if device == "auto":
            import ctranslate2
            device = "cuda" if ctranslate2.get_cuda_device_count() > 0 else "cpu"
        def transcribe(device):
            model = WhisperModel(args.model, device=device,
                                 compute_type="float16" if device == "cuda" else "int8")
            segments, info = model.transcribe(str(audio), language=args.language,
                                              word_timestamps=True, vad_filter=True)
            words, repairs = normalize(segments, duration)
            return words, repairs, info.language
        try:
            words, repairs, language = transcribe(device)
        except RuntimeError as exc:
            if args.device != "auto" or device != "cuda":
                raise
            print(f"CUDA ASR failed, retrying on CPU: {exc}", file=sys.stderr)
            device = "cpu"
            words, repairs, language = transcribe(device)
    if not words:
        raise RuntimeError("No spoken words detected; project unchanged")
    with args.transcript.open("x", encoding="utf-8") as file:
        json.dump(words, file, indent=2, ensure_ascii=False)
        file.write("\n")
    print(json.dumps({"words": len(words), "repaired_timestamps": repairs,
                      "language": language, "device": device}))
    if not args.transcribe_only:
        cmd = [str(editor), "caption-import", str(project), str(args.transcript),
               "--words-per-caption", str(args.words_per_caption)]
        if args.font_id:
            cmd += ["--font-id", args.font_id]
        if args.options:
            cmd += ["--options", str(args.options)]
        subprocess.run(cmd, check=True)


if __name__ == "__main__":
    main()
