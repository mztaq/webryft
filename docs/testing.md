# Validation

The root workspace preserves the legacy frontend. Run:

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release -p websmith-app --locked
```

The native Rune workspace pins Rust 1.99.1. Run `scripts/verify-rune.ps1` for
format, all-target compilation, Clippy, tests, release and screenshots. Use
`-SkipBuild` only to repeat captures of an already built executable.
The verifier also runs `scripts/verify-authoring.ps1`: actual WebView2 tests,
visible native-window captures and scripted text/CSS authoring with exact
source comparison. WebView2 Runtime is required; missing browser support fails
validation instead of skipping tests. `-CaptureCase` supports focused diagnosis;
the default CI run executes every case.

Tests use `App::headless_runtime` with the production keyboard, poll and close
hooks. They exercise clicks, real editor input, native dialog injection,
safe saving, undo after save, dirty-close cancellation and virtual file rows.
Temporary directories isolate filesystem tests. Test/snapshot application state
does not load or write the user's preferences, recent history or recovery files.

The capture matrix writes PNGs and JSON element/accessibility trees under
`experimental/rune/artifacts/` for both themes, minimum/large windows and 2x
scale. Human visual inspection is still necessary. Captures do not establish
visual editing parity, animation quality ratings or latency claims.
Headless Rune cannot draw a native WebView2 HWND. Browser/site evidence comes
from the separate native capture and authoring harness, not placeholder canvases.

`scripts/measure-rune.ps1` launches the real release window with isolated state
and records a scoped idle CPU/memory sample. Its launch timestamp observes the
first native window handle, not first paint or cold-cache startup. Keep the
pointer outside the app during the idle sample. Typing latency, GPU frame
pacing and hardware-comparable benchmarks remain release gates.
