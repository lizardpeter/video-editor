"""Compare Linux native-media builds using identical timeline frame audits."""
import argparse
import json
import os
import statistics
import subprocess
import time
from pathlib import Path


def audit(binary, args):
    command = [binary, "audit-frames", args.project, "--acceleration", "cpu",
               "--start", str(args.start), "--end", str(args.end)]
    start = time.perf_counter()
    with subprocess.Popen(command, stdout=subprocess.PIPE) as proc:
        data = proc.stdout.read()
        _, status, usage = os.wait4(proc.pid, 0)
        proc.returncode = os.waitstatus_to_exitcode(status)
        if proc.returncode:
            raise subprocess.CalledProcessError(proc.returncode, command)
    elapsed = time.perf_counter() - start
    frames = json.loads(data)["frames"]
    if [f["frame"] for f in frames] != list(range(args.start, args.end)):
        raise ValueError("Unexpected frame range")
    return [f["pixels"]["rgba_sha256"] for f in frames], elapsed, usage.ru_maxrss / 1024


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("project", type=Path)
    parser.add_argument("--start", type=int, default=0)
    parser.add_argument("--end", type=int, required=True, help="Exclusive timeline frame")
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if not 1 <= args.runs <= 100 or not 0 <= args.start < args.end:
        parser.error("Use 1–100 runs and a nonempty frame range")
    results = {"before": [], "after": []}
    reference = None
    for i in range(args.runs):
        for name in (reversed(results) if i % 2 else results):
            hashes, elapsed, memory = audit(getattr(args, name).resolve(), args)
            if reference is None:
                reference = hashes
            for frame, (a, b) in enumerate(zip(reference, hashes), args.start):
                if a != b:
                    raise ValueError(f"RGBA mismatch at timeline frame {frame} in {name}")
            results[name].append((elapsed, memory))
    report = {"matching_frames": len(reference), "runs": args.runs}
    for name, samples in results.items():
        seconds, memory = zip(*samples)
        report[name] = {"median_seconds": statistics.median(seconds),
                        "median_peak_mib": statistics.median(memory)}
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
