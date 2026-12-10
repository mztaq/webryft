# Retained website views: measurements and decisions

The follow-up [performance engineering report](performance-engineering.md)
records source/asset benchmarks, native library and compiler experiments,
retained editor layout, viewport filling and the expanded corpus with its limits.

Measured locally on 2026-12-09 before and after changing the synchronization
architecture. WebView2 remains the website renderer; Rune remains the native UI.
This checkpoint removes repeated navigation from ordinary view changes. It does
not establish a universal sub-16.7 ms input-to-photon guarantee.

## Workload and definitions

Windows 10.0.26200, Intel i7-1260P (16 logical processors), Intel Iris Xe driving
the display, NVIDIA MX550 also installed; Rune reported a 100 Hz display. Rust
1.99.1 release builds. Each of three runs opens the original offline
`tests/fixtures/igcse-site`, with a fresh WebView2 profile, 32 switches in the order
Split/Live/Code/Design and eight unsaved source updates. The first four switches
warm both mode families; the remaining 84 switches and 24 updates are aggregated.
Source changes insert harmless comments into an isolated buffer, without saving.

Baseline: commit `6dea318`, instrumented before architectural changes. Final:
the retained-controller implementation in this change, profile group
`final-validated`. All values are milliseconds; p95 is nearest rank. Full
per-switch values, frame CPU summaries, memory samples and controller counters
are in the [baseline JSON](benchmarks/views-baseline-2026-12-09.json) and
[optimized JSON](benchmarks/views-optimized-2026-12-09.json).

“Ready at native frame” means that the browser has acknowledged the current
document revision and Rune has drawn the requested mode. It measures neither
browser-child scanout nor physical photons. The baseline records readiness on
the first benchmark poll after both conditions; the optimized recorder can also
observe readiness in Rune's drawn-frame hook, avoiding an extra polling turn.
The separately retained `observed_ready_ms` metric uses the polling boundary for
both builds. DXGI timestamps, where available, measure Rune scanout for the
associated frame, not WebView2's independent HWND presentation. The baseline's
first native frame could precede browser reload completion by about two seconds.

Startup starts at State initialization and ends at the first ready browser
acknowledgement. It excludes process-loader time and is **fresh-profile startup
with warm OS caches**, not reboot/cold-disk startup. Frame timings cover the
native window, not a browser-only offscreen mockup. GPU startup is forced for
Rune telemetry; production retains the existing adaptive/GPU policy. The final
wrapper explicitly foregrounds the window; baseline relied on normal launch
foregrounding. Runs share a normal desktop, so power, scheduling and thermal
variation remain limitations. No visible engine benchmarks ran concurrently.

## Results

| Metric | Baseline | Optimized |
| --- | ---: | ---: |
| Fresh-profile startup median | 3420.97 | 3234.99 |
| Fresh-profile startup maximum | 3434.91 | 3260.96 |
| Warm ready at native frame median | 2051.04 | 5.49 |
| Warm ready at native frame p95 | 2074.80 | 7.64 |
| Warm ready at native frame maximum | 2144.07 | 12.12 |
| Warm polling-observed readiness median | 2051.04 | 10.44 |
| Warm polling-observed readiness p95 | 2074.80 | 20.47 |
| First native-frame DXGI scanout median | 19.86 | 19.86 |
| First native-frame DXGI scanout p95 | 29.91 | 29.80 |
| Source-to-browser acknowledgement median | 2300.18 | 90.08 |
| Source-to-browser acknowledgement p95 | 2310.34 | 90.53 |
| Navigations per run | 33 | 2 |
| PNG capture requests per run | 33 | 10 |

Warm native-frame medians by mode: Code **5.72**, Design **5.34**, Split **4.01**,
Live **6.83**. Their p95 values are **7.01**, **6.92**, **4.55**, **9.29**.
All 84 final native-readiness samples were below 16.7 ms. An earlier three-run
batch measured 6.17 ms median/10.55 ms p95, with one Live sample at 17.41 ms.
This meets the target for the final fixture sample, not universally or for full
display scanout. Fresh-profile startup varied across earlier batches up to
4.82 seconds; this small sample does not establish a startup improvement.

Profiling also found an avoidable intermediate show/hide when entering Code from
Live. Keeping the active controller unchanged while hiding both removed that
transition. Before the fix, Code's median native-frame latency was 21.88 ms in a
separate three-run sample. Lowering Rune's GPU frame-latency option to one in
another three-run experiment did not improve the scanout tail; production does
not change that setting. `WEBRYFT_PROFILE_FRAME_LATENCY=1` is benchmark-only.

Per-run median application-private memory was 81.40–81.63 MiB before and
79.51–80.01 MiB after. Process-tree private memory was 444.83–453.77 MiB before
and 461.78–463.79 MiB after: retaining two contexts increases browser memory.
Summed working sets were 576.97–581.48 MiB and 631.06–638.27 MiB; shared resident
pages can be double-counted. These are samples throughout this workload, not
unique physical memory or peak-capacity promises.

A separate 10.131-second idle sample after visiting Live and returning to Code
used 15.625 ms of application CPU and 62.5 ms across its eight-process tree
(0.617% of one logical CPU). Application/tree private memory was 76.82/397.50 MiB.
The profiler's 2 ms measurement timer was absent. One idle sample does not
establish a near-zero CPU guarantee; arbitrary authored scripts can cost more.

## Implementation and boundaries

- Two persistent controllers share an STA-local, weakly pooled WebView2
  environment. Code/Design/Split use the script-blocked authoring context; Live
  uses a separate script-enabled context. Controllers prewarm when HTML opens;
  Live document scripts first execute only after an explicit Live request.
- A synchronized mode change changes visibility/bounds and retains cached Rune
  fallback pixels. It does not parse source, navigate or request a fresh PNG.
  Passive selection restoration also avoids redundant captures and never moves
  the source caret or switches the user's active tools panel.
- Owned source parsing/annotation runs on a sleeping background worker. Typing
  has a 75 ms trailing debounce capped at 150 ms during continuous input. Queued
  work coalesces; document identity, edit epoch and exact buffer content fence
  results. WebView2 COM stays on Rune's STA with asynchronous completions and
  deferred background asset reads; there is no nested COM wait loop.
- The isolated agent uses locally embedded MIT-licensed
  [morphdom](https://github.com/patrick-steele-idem/morphdom). It compares previous
  authored snapshots with incoming source before reconciling changed subtrees,
  preserving unchanged Live runtime mutations, DOM identity/listeners, input
  values, focus/caret and scroll where the source permits. Linked CSS updates use
  revisioned stylesheet requests and unsaved buffers without page navigation.
- Browser events are batched per microtask, with selection deduplication and
  revision/context checks. One in-flight patch plus a latest queued revision
  prevents overlapping stale writes. Plain-text visual input publishes after
  75 ms while typing and on blur; the source echo retains its active caret.
  Native visual patches and code changes retain the existing source undo/save
  lifecycle; no page serialization or generated Live markup is saved.
- In-flight visual drafts survive earlier source echoes and republish against
  the new revision. A view change during an active or unsynchronized visual text
  edit first waits for the final source acknowledgement, avoiding lost keystrokes.
  This flush applies to outstanding drafts; synchronized warm switches remain
  immediate. Real-browser tests retain the newer draft/caret across an older echo
  and require the final committed acknowledgement before leaving that edit.
- Document/base/meta changes, Live script changes and explicit Refresh require
  navigation. Hidden Live navigations wait for activation so new scripts do not
  run just because the user typed in Code. Removing/replacing nodes can naturally
  invalidate selection/form state. External selector editing and dynamic Live
  DOM authoring remain outside this checkpoint.

Microsoft recommends minimizing unnecessary initialization and resource costs in
its [performance guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance).
The COM ownership and callback design follows its
[threading model](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/threading-model).

## Security and options evaluated

No SmartScreen, browser sandbox, site isolation or GPU security flags are disabled.
Web messaging and host objects are disabled. Editing commands/bindings exist
only in a private CDP isolated world; native receivers require the precise
execution-context ID, revision, operation allowlist, payload bound and active
Design context. Live messages cannot edit source. Design suppresses authored
scripts; the overlay uses a closed shadow root without rewriting element styles.
Main-world tests assert that both the agent and native binding are undefined.
This follows WebView2's [security guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security);
it is not a comprehensive hostile-web-content penetration audit.

- **Shared buffers:** not added. This fixture transfers only a few KiB per
  debounced source update; final recorded DOM work was roughly 1.9 ms in Design
  and 2.7 ms in Live. There is no measured transfer bottleneck demonstrating a
  meaningful shared-buffer benefit. A buffer protocol adds lifetime and
  privileged-message complexity; large-file payload/IPC benchmarks should precede
  that change. See [ICoreWebView2SharedBuffer](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2sharedbuffer).
- **Virtual host mapping:** evaluated against Microsoft's
  [local-content guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/working-with-local-content).
  Webryft already serves its secure `webryft.local` origin with asynchronous,
  canonical-project-confined resource handling and in-memory unsaved overrides.
  Filesystem mapping was deferred: the measured bottleneck was repeated
  navigation, and equivalent path/reparse-point guards and overlay semantics
  would need separate validation before replacing the current handler. No asset
  speedup or mapping security equivalence is asserted without that benchmark.
- **Suspension:** hidden controllers remain warm. The measured fixture's idle
  CPU does not justify freezing authored timers/media by default, and no
  suspension/resumption latency advantage has been established. A future opt-in
  power policy needs script-heavy, long-hidden and resume measurements using
  [TrySuspend/Resume](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2_3).

## Isolated alternative-engine evaluation

All reference sources and binaries are outside application dependencies in
`.references/engines`. Their code was inspected; none replaces Rune or WebView2.
The [engine evidence JSON](benchmarks/engines-2026-12-09.json) includes workload
results, memory samples and binary/source identities. These workloads differ and
must not be treated as a controlled ranking of equivalent embedded browsers.

| Engine | Actual isolated experiment | Finding |
| --- | --- | --- |
| [Blitz](https://github.com/DioxusLabs/blitz), `967f97f` | Built upstream release screenshot example; three runs of the offline fixture, width 1000/scale 2 | Process-to-exit 231–282 ms, sampled peak private memory 29.90–30.34 MiB; static image workload, not a script-enabled authoring browser |
| [Servo](https://github.com/servo/servo), official Windows v0.8.0 | Fresh owned launch with `--multiprocess --sandbox` | Launch reports sandboxing unsupported on Windows; no secure benchmark response. Sandbox was not removed to obtain numbers |
| [CEF](https://github.com/chromiumembedded/cef), official client 156.0.34/Chromium 156.0.8078.129 | Three fresh-profile localhost runs, fonts/images ready, 40 rAF intervals and 30 text/style/layout mutations, visible 1024×705 content viewport | Startup-to-ready-rAF 2459–3870 ms; frame medians 10 ms; mutation medians 1.35–1.60 ms; process-tree private samples 285–415 MiB |

Blitz's upstream timing logs report 165–210 ms total, including 128–174 ms PNG
encoding/writing, with 21–23 ms buffer rendering. Its inspected image preserves
the fixture's general layout, SVG, typography and table spans, but this static
embedding does not execute the fixture script or show functional video controls.
It cannot establish Live/security/interaction parity. CEF correctly rendered
the fixture's CSS, local image, rowspan/colspan, video controls and Live status;
screenshots were inspected. No `--no-sandbox` arguments were observed in its
owned process tree, but that is not a sandbox certification. CEF was a standalone
vendor client, not an equivalent Rune/WebView2 integration. Servo's blocked
secure Windows launch provides no comparable latency/memory result.

Downloaded binary checks: Servo ZIP SHA-256
`0fca2f4d7e6107304631f7b9031edf0df2c3d88e0570cd19cde2ef90379bee8c`;
CEF archive vendor SHA-1 `ee7e9f41e255fc798ba115a4d914167fb815e26e`, independently
computed SHA-256 `18d91d626e515ccb5c917fb0e690cb3b82d86b8bf811e852673b511bd60e906a`.
No experiment demonstrates a substantial, secure, functionally equivalent
advantage sufficient to replace WebView2.

## Reproduction and remaining measurements

```powershell
cargo +1.99.1 build --manifest-path experimental/rune/Cargo.toml --locked --release
./scripts/profile-views.ps1 -Name current -Runs 3
python scripts/summarize-views.py experimental/rune/artifacts/performance/current
./scripts/measure-retained-idle.ps1
./scripts/verify-rune.ps1
python scripts/benchmark-engines.py cef PATH_TO_OFFICIAL_CEFCLIENT --runs 3
python scripts/benchmark-blitz.py PATH_TO_BUILT_BLITZ_SCREENSHOT
```

Profiling and native verification create real foreground windows; run them
sequentially to avoid occlusion throttling. Raw logs/profiles/screenshots remain
in ignored `experimental/rune/artifacts`; published JSON omits personal paths.
The app's `--profile-views` mode is isolated and never publishes Discord activity.
Normal editing has no profiler timer or frame log. Local native verification
checks exact saved HTML, unchanged external CSS, visual text/style edits,
configured table insertion, undo/redo and all four modes. Headless captures
inspect Rune layout; native captures inspect real WebView2 pixels.

Remaining performance gates include child-HWND presentation/physical scanout,
rapid continuous typing under sustained large-file load, script-heavy sites,
viewport/video scroll fidelity under structural changes, cold-disk startup,
power-policy experiments and multiple refresh rates/hardware configurations.
No 60–144 Hz, universal sub-16.7 ms or complete migration claim follows from this
small-fixture checkpoint.
