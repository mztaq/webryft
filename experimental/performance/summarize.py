"""Summarize completed native-window measurements using nearest-rank percentiles."""
import json
import math
from pathlib import Path
import statistics
import sys


def distribution(values):
    values = sorted(v for v in values if v is not None)
    if not values:
        return None
    return {"n": len(values), "median": statistics.median(values),
            "p95": values[math.ceil(.95 * len(values)) - 1],
            "p99": values[math.ceil(.99 * len(values)) - 1], "max": values[-1]}


for argument in sys.argv[1:]:
    path = Path(argument)
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    result = {"path": str(path)}
    for metric in ["native_frame_ms", "ready_ms", "observed_ready_ms", "child_pixel_observed_ms"]:
        result[metric] = distribution([s.get(metric) for s in data["samples"]])
    sequences = {s["frame_seq"] for s in data["samples"]}
    frames = [f for f in data.get("frames", []) if "phases_cpu_ms" in f and f["seq"] in sequences]
    if frames:
        result["sample_frame_phase_cpu_ms_inclusive"] = {
            name: distribution([f["phases_cpu_ms"][i] for f in frames])
            for i, name in enumerate(["view", "commit", "layout", "text", "paint", "apply"])}
        result["sample_frame_phase_rust_allocated_bytes_inclusive"] = {
            name: distribution([f["phase_allocations_count_bytes"][i][1] for f in frames])
            for i, name in enumerate(["view", "commit", "layout", "text", "paint", "apply"])}
    print(json.dumps(result, indent=2))
