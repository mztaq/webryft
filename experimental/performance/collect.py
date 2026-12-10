"""Export raw, comparable measurements; redact machine-specific absolute paths."""
from pathlib import Path
import hashlib
import json
import subprocess

ROOT = Path(__file__).resolve().parents[2]
ARTIFACTS = ROOT / "experimental/rune/artifacts"
OUTPUT = ROOT / "docs/benchmarks/performance-engineering"


def command(*args):
    return subprocess.check_output(args, cwd=ROOT).decode("utf-8").strip()


def redact(value):
    if isinstance(value, dict):
        return {k: redact(v) for k, v in value.items()}
    if isinstance(value, list):
        return list(map(redact, value))
    if isinstance(value, str):
        for path, label in [(ROOT, "<workspace>"), (Path.home(), "<user>")]:
            value = value.replace(str(path), label).replace(path.as_posix(), label)
    return value


def main():
    sources = []
    for name in ["baseline-core", "linear-shared-core", "paired-final", "libraries", "streams", "webview-large"]:
        sources.append((ARTIFACTS / f"performance-engineering/{name}.json", f"source/{name}.json"))
    summary = ARTIFACTS / "performance-engineering/corpus-final-summary.json"
    if summary.exists():
        sources.append((summary, "native/corpus-summary.json"))
    retained = ARTIFACTS / "performance-engineering/corpus-retained-summary.json"
    if retained.exists():
        sources.append((retained, "native/corpus-retained-summary.json"))
    final = ARTIFACTS / "performance-engineering/corpus-release-summary.json"
    if final.exists():
        sources.append((final, "native/corpus-release-summary.json"))
    lazy = ARTIFACTS / "performance-engineering/corpus-lazy-summary.json"
    if lazy.exists():
        sources.append((lazy, "native/corpus-lazy-summary.json"))
    native = ARTIFACTS / "performance-engineering/corpus-lazy-native-summary.json"
    if native.exists():
        sources.append((native, "native/corpus-lazy-native-summary.json"))
    compiler = ARTIFACTS / "compiler/engineering-final-01"
    sources += [(p, f"compiler/{p.name}") for p in sorted(compiler.glob("*.json"))]
    for name in ["engineering-baseline-01", "engineering-native-01", "engineering-child-01",
                 "phase-css-1m-top", "phase-css-1m-wrap", "phase-css-1m-paragraphs", "phase-css-1m-gutter", "engineering-native-window-probe", "engineering-final-child"]:
        sources += [(p, f"native/{name}/{p.name}") for p in sorted((ARTIFACTS / f"performance/{name}").glob("*.json"))]
    sources += [(p, f"idle/{p.name}") for p in sorted((ARTIFACTS / "idle/engineering-01").glob("*.json"))]
    for directory in sorted((ARTIFACTS / "performance").glob("engineering-corpus-final-*")):
        sources += [(p, f"native/{directory.name}/{p.name}") for p in sorted(directory.glob("*.json"))]
    for directory in sorted((ARTIFACTS / "performance").glob("engineering-retained-*")):
        sources += [(p, f"native/{directory.name}/{p.name}") for p in sorted(directory.glob("*.json"))]
    for directory in sorted((ARTIFACTS / "performance").glob("engineering-release-*")):
        sources += [(p, f"native/{directory.name}/{p.name}") for p in sorted(directory.glob("*.json"))]
    for directory in sorted((ARTIFACTS / "performance").glob("engineering-lazy-*")):
        sources += [(p, f"native/{directory.name}/{p.name}") for p in sorted(directory.glob("*.json"))]
    for directory in sorted((ARTIFACTS / "idle").glob("engineering-final-*")):
        sources += [(p, f"idle/{directory.name}/{p.name}") for p in sorted(directory.glob("*.json"))]
    phase_idle = ARTIFACTS / "idle/phase-idle-css.json"
    if phase_idle.exists():
        sources.append((phase_idle, "idle/diagnostics/phase-idle-css.json"))
    motion = ARTIFACTS / "idle/engineering-idle-motion-css/Code.motion.jsonl"
    if motion.exists():
        sources.append((motion, "idle/diagnostics/Code.motion.json"))
    for name in ("engineering-idlefix-css", "engineering-idle-gpu-css", "engineering-idle-trace-css", "engineering-idle-phases-css"):
        sources += [(p, f"idle/diagnostics/{name}/{p.name}") for p in sorted((ARTIFACTS / "idle" / name).glob("*.json"))]
    # Preserve failed trial diagnostics as well as their memory samples. These
    # remain explicitly failed runs, never entries in completed percentiles.
    for prefix in ("engineering-corpus-final-", "engineering-retained-", "engineering-lazy-"):
        for directory in sorted((ARTIFACTS / "performance").glob(prefix + "*")):
            if (directory / "run-1.failure.json").exists():
                log = directory / "run-1.stderr.log"
                if log.exists():
                    sources.append((log, f"native/{directory.name}/run-1.stderr.json"))
    exported = []
    for source, name in sources:
        target = OUTPUT / name
        target.parent.mkdir(parents=True, exist_ok=True)
        raw = source.read_text(encoding="utf-8-sig")
        if source.suffix == ".jsonl":
            value = [json.loads(line) for line in raw.splitlines()]
        else:
            value = {"stderr": raw} if source.suffix == ".log" else json.loads(raw)
        target.write_text(json.dumps(redact(value), separators=(",", ":"))
                          + "\n", encoding="utf-8")
        exported.append({"path": name, "sha256": hashlib.sha256(target.read_bytes()).hexdigest()})
    references = {p.name: command("git", "-C", str(p), "rev-parse", "HEAD")
                  for p in sorted((ROOT / ".references/performance").iterdir()) if (p / ".git").exists()}
    source_files = []
    for name in sorted(set(command("git", "ls-files", "--cached", "--others", "--exclude-standard").splitlines())):
        path = Path(name)
        if (name.startswith(("crates/", "experimental/rune/src/", "experimental/performance/src/", "scripts/", ".github/workflows/"))
                and path.suffix in (".rs", ".cpp", ".h", ".js", ".py", ".ps1", ".yml")) or path.name in ("Cargo.toml", "Cargo.lock"):
            data = (ROOT / path).read_bytes().replace(b"\r\n", b"\n")
            source_files.append({"path": name, "sha256_lf": hashlib.sha256(data).hexdigest()})
    metadata = {
        "base_commit": command("git", "rev-parse", "HEAD"),
        "working_tree_dirty": bool(command("git", "status", "--porcelain")),
        "rustc": command("rustc", "+1.99.1", "-Vv"),
        "reference_revisions": references,
        "idle_run_scope": "Final native runs enumerate PID-scoped visible Webryft windows and check non-minimized bounds during each interval. Earlier windowPresented flags assumed presentation after initial setup. Diagnostic runs include instrumentation or rejected callback/GPU-startup experiments. Sample files saved before a cleanup failure do not mean the complete run passed.",
        "completed_final_native_corpus": "native/corpus-lazy-native-summary.json: 20 completed workloads; failed visibility attempts excluded. First valid retries were used, never selected by latency.",
        "completed_final_idle_runs": ["engineering-final-native-code-retry1/Code.json", "engineering-final-native-design-retry1/Design.json", "engineering-final-native-split-retry2/Split.json", "engineering-final-native-live-retry2/Live.json", "engineering-final-native-css-finish-retry2/Code.json"],
        "idle_cleanup_failures": {
            "engineering-final-visible-site": "Stopped after Split: owned window close timeout; earlier samples assumed visibility.",
            "engineering-final-lazy-css": "Samples saved; owned window close timeout; interval visibility was not verified.",
            "engineering-final-verified-css": "Interval visibility verified and samples saved; owned window close timeout.",
            "engineering-final-systemclose-css": "Interval visibility verified and samples saved; owned window close timeout.",
            "engineering-final-close-trace-css": "Aborted before sampling because final bounds changed. Close diagnostics reported a clean close decision and completed shutdown.",
        },
        "native_corpus_interruption": {"engineering-lazy-html-1048576": "Harness rejected a hidden/minimized owned window. This run is excluded from completed percentiles; eight earlier post-fill workloads completed with visibility validation."},
        "source_files_lf_normalized": source_files,
        "exported": exported,
        "scope": "Raw samples retain individual run scope and instrumentation flags. Source fingerprints describe the final export, not retrospective source provenance for intermediate prototypes. The base commit is not a claim that the dirty implementation was published at that revision. Machine-specific path prefixes are redacted. No failed/partial run is substituted for a completed comparison.",
    }
    OUTPUT.mkdir(parents=True, exist_ok=True)
    (OUTPUT / "manifest.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    print(f"Exported {len(exported)} datasets to {OUTPUT}")


if __name__ == "__main__":
    main()
