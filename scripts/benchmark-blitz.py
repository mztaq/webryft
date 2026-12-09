"""Run the upstream Blitz static screenshot workload; not a browser parity test."""
import argparse
import ctypes
import json
from pathlib import Path
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]


class Counters(ctypes.Structure):
    _fields_ = [("cb", ctypes.c_ulong), ("PageFaultCount", ctypes.c_ulong)] + [
        (key, ctypes.c_size_t) for key in ("PeakWorkingSetSize", "WorkingSetSize",
        "QuotaPeakPagedPoolUsage", "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage",
        "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage", "PrivateUsage")]


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("executable", type=Path)
    args = parser.parse_args()
    exe = args.executable.resolve()
    out = ROOT / "experimental/rune/artifacts/engines/blitz"
    out.mkdir(parents=True, exist_ok=True)
    kernel = ctypes.windll.kernel32
    kernel.OpenProcess.argtypes = [ctypes.c_ulong, ctypes.c_bool, ctypes.c_ulong]
    kernel.OpenProcess.restype = ctypes.c_void_p
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    ctypes.windll.psapi.GetProcessMemoryInfo.argtypes = [ctypes.c_void_p, ctypes.POINTER(Counters), ctypes.c_ulong]
    results = []
    for i in range(3):
        with (out / f"run-{i}.log").open("wb") as log:
            started = time.perf_counter()
            p = subprocess.Popen([str(exe), (ROOT / "tests/fixtures/igcse-site/index.html").as_uri(), "1000"], stdout=log, stderr=log)
            handle = kernel.OpenProcess(0x0410, False, p.pid)
            peak = private = 0
            while p.poll() is None:
                sample = Counters(); sample.cb = ctypes.sizeof(sample)
                if handle and ctypes.windll.psapi.GetProcessMemoryInfo(handle, ctypes.byref(sample), sample.cb):
                    peak = max(peak, sample.PeakWorkingSetSize)
                    private = max(private, sample.PrivateUsage)
                time.sleep(.005)
            if handle:
                kernel.CloseHandle(handle)
            if p.returncode:
                raise RuntimeError(f"Blitz screenshot failed: {p.returncode}")
            results.append({"processToExitMs": (time.perf_counter() - started) * 1000,
                            "peakWorkingMiB": peak / 1048576, "sampledPeakPrivateMiB": private / 1048576})
    (out / "runs.json").write_text(json.dumps(results, indent=2), encoding="utf-8")
    print(json.dumps(results, indent=2))
