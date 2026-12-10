"""Summarize serial native corpus runs; retain links to every raw dataset."""
import json
import argparse
import math
from pathlib import Path
import statistics

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = ROOT / "experimental/rune/artifacts/performance"


def distribution(values):
    values = sorted(v for v in values if v is not None)
    if not values:
        return None
    return {"n": len(values), "median": statistics.median(values),
            "p95": values[math.ceil(.95 * len(values)) - 1],
            "p99": values[math.ceil(.99 * len(values)) - 1], "maximum": values[-1]}


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("--prefix", default="engineering-corpus-final")
parser.add_argument("--output", default="corpus-final-summary.json")
args = parser.parse_args()
rows = []
excluded = []
for directory in sorted(ARTIFACTS.glob(args.prefix + "-*")):
    path = directory / "run-1.json"
    failure = directory / "run-1.failure.json"
    system_path = directory / "run-1.system.json"
    if failure.exists() or not system_path.exists():
        excluded.append({"workload": directory.name, "reason": "failed or incomplete run; no completed system metadata"})
        continue
    if not path.exists():
        continue
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    system = json.loads(system_path.read_text(encoding="utf-8-sig"))
    row = {"workload": directory.name.removeprefix(args.prefix + "-"),
           "cold_ready_from_state_init_ms": data["cold_ready_from_state_init_ms"],
           "cold_ready_from_launcher_ms": data.get("cold_ready_from_launcher_ms"),
           "binary_sha256": system["binarySha256"], "samples": len(data["samples"]),
           "peak_app_private_mib": max(v["appPrivateMiB"] for v in system["memory"]),
           "peak_tree_private_mib": max(v["treePrivateMiB"] for v in system["memory"])}
    for kind in ["typing", "switch", "source_sync"]:
        samples = [s for i, s in enumerate(data["samples"]) if s["kind"] == kind and (kind != "switch" or i >= 4)]
        if samples:
            row[kind] = {metric: distribution([s.get(metric) for s in samples])
                         for metric in ["native_frame_ms", "ready_ms", "observed_ready_ms"]}
    row["drawn_frame_update_ms"] = distribution([f["update_ms"] for f in data["frames"] if f["outcome"] == "Drawn"])
    row["drawn_frame_encode_ms"] = distribution([f["encode_ms"] for f in data["frames"] if f["outcome"] == "Drawn"])
    rows.append(row)
result = {"scope": "Normal release, serial native windows, warm OS caches, fresh browser profiles; eight sequential visible edits per code file and 28 warm switches plus eight source acknowledgements per HTML site. Script dispatch is not physical input. This is one run per workload, not a baseline speedup claim. Nearest-rank tails at n=8 have weak resolution. Native-frame readiness excludes browser-child presentation. Frame distributions include settling/benchmark polling. Memory sampling is coarse and can miss peaks.", "completed_workloads": len(rows), "excluded": excluded, "results": rows}
output = ARTIFACTS.parent / "performance-engineering" / args.output
output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
print(f"Summarized {len(rows)} completed workloads: {output}")
