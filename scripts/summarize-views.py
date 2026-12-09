"""Summarize opt-in native view profiles without publishing personal paths."""
import argparse
import json
import math
from pathlib import Path
import statistics


def summary(values):
    values = sorted(v for v in values if v is not None)
    if not values:
        return None
    return {"n": len(values), "p50": statistics.median(values),
            "p95": values[math.ceil(len(values) * .95) - 1], "max": max(values)}


def summarize(directory):
    runs = []
    for path in sorted(directory.glob("run-*.json")):
        if path.name.endswith(".system.json"):
            continue
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        metadata = json.loads(path.with_suffix(".system.json").read_text(encoding="utf-8-sig"))
        warm = [v for v in data["samples"] if v["kind"] == "switch"][4:]
        frames = {v["seq"]: v for v in data["frames"]}
        for sample in warm:
            frame = frames.get(sample["frame_seq"], {})
            scanout = frame.get("scanout_ms")
            sample["scanout_latency_ms"] = None if scanout is None else scanout - sample["request_ms"]
        runs.append({"cold_ready_ms": data["cold_ready_from_state_init_ms"],
                     "renderer": data["renderer"], "warm_samples": warm,
                     "sync_samples": [s for s in data["samples"] if s["kind"] == "source_sync"],
                     "frame_cpu_update_ms": summary(f.get("update_ms") for f in data["frames"]),
                     "frame_cpu_encode_ms": summary(f.get("encode_ms") for f in data["frames"]),
                     "memory": {key: summary(m[key] for m in metadata["memory"])
                                for key in ("appPrivateMiB", "treePrivateMiB", "treeWorkingMiB")}})
    if not runs:
        raise ValueError("No complete profiles")
    warm = [s for r in runs for s in r["warm_samples"]]
    return {"machine": {key: metadata[key] for key in ("os", "cpu", "gpu", "logicalProcessors")},
            "cold_ready_ms": summary(r["cold_ready_ms"] for r in runs),
            "warm_ready_ms": summary(s["ready_ms"] for s in warm),
            "warm_native_frame_ms": summary(s["native_frame_ms"] for s in warm),
            "warm_observed_ready_ms": summary(s.get("observed_ready_ms", s["ready_ms"]) for s in warm),
            "warm_scanout_ms": summary(s["scanout_latency_ms"] for s in warm),
            "mode_ready_ms": {mode: summary(s["ready_ms"] for s in warm if s["mode"] == mode)
                              for mode in ("Code", "Design", "Split", "Live")},
            "source_sync_ms": summary(s["ready_ms"] for r in runs for s in r["sync_samples"]),
            "runs": runs}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    result = summarize(args.directory)
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: v for k, v in result.items() if k != "runs"}, indent=2))
