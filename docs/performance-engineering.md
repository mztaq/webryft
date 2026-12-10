# Performance engineering measurements

This pass targets the Rune branch. Rust owns application state and document
semantics. Original C++ components implement bounded SIMD span comparisons and
a read-only agile Windows file stream. Rune and WebView2 remain the UI and website
renderer. No language-statistics overrides, unused assembly or shader files are
added.

## Measurement scope

Local Windows 10.0.26200, Intel i7-1260P, 16 logical processors, Intel Iris Xe
display GPU and NVIDIA MX550, Rust 1.99.1/MSVC. Runs use ordinary desktop power,
scheduling and thermal conditions. Timings are milliseconds. Percentiles use
nearest rank; p99/max with 3 or 11 samples have weak tail resolution. Warm OS
caches are not cold-disk measurements. Process-tree resident sums can count shared
pages more than once. Allocation counters cover Rust's allocator, not Chromium,
COM, libgit2, tree-sitter or C++ internal allocations.

The isolated harness lives in `experimental/performance`, outside the application
workspace. `paired` mode compares the old preview implementation and asserts
complete byte equality against the new builder. `quick` omits that slow oracle
for compiler experiments. Allocation counting is opt-in, so normal timing runs
avoid instrumentation overhead. Input documents cover 10 KiB, 100 KiB, 1 MiB,
5 MiB and 16 MiB, plus 1,000/10,000/50,000-element pages and 10,000 sorting keys.

Raw samples and reference revisions are exported under
[`benchmarks/performance-engineering`](benchmarks/performance-engineering/manifest.json).
`experimental/performance/collect.py` reproduces that export from local artifacts;
it redacts machine-specific path prefixes without changing numeric measurements.

## Paired source measurements

| Operation | Size | Baseline median | New median | New p95/p99/max |
| --- | ---: | ---: | ---: | ---: |
| Annotated HTML preview | 5 MiB | 869.944 | 2.402 | 2.857 |
| Annotated HTML preview | 16 MiB | 9561.214 | 6.907 | 8.774 |
| Recovery preparation: two owned buffers vs persistent reconciliation | 5 MiB | 3.308 | 0.554 | 1.625 |
| Recovery preparation: two owned buffers vs persistent reconciliation | 16 MiB | 11.147 | 3.649 | 5.041 |
| Full HTML parsing vs proven leaf-text reanalysis | 5 MiB | 40.623 | 1.117 | 1.677 |
| Full HTML parsing vs proven leaf-text reanalysis | 16 MiB | 100.034 | 4.855 | 5.228 |
| Directory lowercase keys | 10,000 entries | 42.507 | 3.605 | 4.354 / 4.430 / 4.430 |

Large new operations use 11 samples; large legacy preview uses 3 because it
takes seconds per sample. Sorting uses 31. These are operation measurements,
not whole-application speedups. In particular, persistent reconciliation still
scans Rune's current String to discover changes. It is not an O(log n) typing
claim. The Ropey clone/edit microbenchmark's approximately 2 microseconds at
16 MiB assumes an already-known edit position and excludes that scan.

`Html::preview` preallocates its output and appends source slices and annotations
in ascending order. Saved/clean source uses immutable shared UTF-8. Recovery
queues persistent rope snapshots and streams JSON into an atomic, synced journal.
There is one latest draft per open document, bounded wake/error channels, a 600 ms
quiet deadline and a two-second maximum pending deadline. Filesystem I/O and
`fsync` can extend physical persistence beyond that scheduling deadline. Atomic
document saves and external-modification conflict checks remain separate.

Formatting runs on Rune's bounded background executor. Document identity,
revision and exact buffer equality fence the result before one undoable edit.
The source worker holds one active preparation, one latest pending request and
one latest completed result. Monotonic previews can progress while typing
continues; browser edits still require an exact source match. An older preview
cannot write over newer editor content.

## Browser synchronization and assets

Navigation signatures for scripts, base and meta elements are prepared away
from the STA and shared across proven data-only edits. Unchanged HTML reuses its
parsed model and annotated source. Unchanged stylesheets are not retransmitted;
only changed override URLs trigger stylesheet reloads.

Conservative leaf edits adjust exact byte spans and send bounded decoded text
updates. Structural, raw-text, ambiguous and oversized edits fall back to full
tokenization/reconciliation. A delta is valid only against its exact predecessor
source identity and browser revision. Missing or runtime-mutated targets request
a full patch before acknowledging that revision. Browser authored snapshots
retain one coherent private tree, avoiding detached historical document retention.
Undo, active drafts, caret, form state and scroll preservation remain tested.

The actual-browser workload used 31 updates per size in each retained canvas.
At approximately 16 MiB it sent at most 238 UTF-8 bytes per leaf update, with
about 11 ms median protocol acknowledgement. Component readiness was about
12 ms median, with tails around 180 ms after large reconciliations. The test
message pump sleeps 5 ms. This excludes Rune editor work and child presentation.
Full 16 MiB transfers still cost about 22 ms serialization and 25 ms UTF-16
conversion; full reconciliation can exceed a second. Shared buffers and a
custom Unicode adapter were not retained: common edits no longer transfer large
buffers, and DOM work dominates large full updates.

Original C++ file streams retain already-opened files rather than copying an
entire asset into Rust and then into an OS memory stream. Four workers per
controller open resources through a bounded queue; navigation generations
cancel obsolete work and clear queued requests. Up to 4,096 deferrals and 64
completed handles are pending per controller; resource URLs are capped at 16 KiB.
Workers sleep on a condition variable. The opened handle's final path is checked against the
canonical project root and the existing 128 MiB limit remains. The COM object
owns exactly one handle, serializes position changes and aggregates the free
threaded marshaler. All WebView2 methods stay on the STA.

An end-to-end fidelity check caught a 64-request admission limit dropping 32 of
96 image requests despite the page becoming ready. Admission now queues the
burst while retaining four workers. The real-browser test asserts all 96 SVGs
finish with their expected natural dimensions; readiness alone is insufficient.
The earlier image-heavy timing did not represent a fully loaded 96-image page.

| Warm asset operation | Buffered Rust + OS memory stream | C++ file stream |
| --- | ---: | ---: |
| 1 MiB setup median | 0.976 | 0.030 |
| 1 MiB complete read + byte verification median | 1.155 | 0.214 |
| 16 MiB setup median | 15.975 | 0.033 |
| 16 MiB complete read + byte verification median | 20.569 | 5.688 |

This compares algorithms and ownership, not equivalent Rust/C++ implementations.
It excludes project-root resolution and cold disk I/O. C++ allocation interiors
are outside Rust allocation counts. Kernel tests cover unaligned offsets,
all vector boundaries, mismatch positions and forced baseline CPU paths. Stream
tests cover exact bytes, EOF, seeking, rejected writes and agile cross-thread
ownership. AVX2 resides in a separate translation unit and is selected only after
Rust's CPU/OS detection. Baseline SSE2/scalar implementations remain available;
no whole-binary native-CPU compiler flag is used.

## Native-window results

Three fresh-profile runs per binary used the offline IGCSE fixture, 32 switches
and eight unsaved comment insertions. The first four switches warm caches;
84 warm switches and 24 source updates are aggregated. Baseline is the previously
published `e5869e4` binary. See also [the earlier view report](performance-views.md).

| Metric | Baseline | Initial optimized candidate |
| --- | ---: | ---: |
| Fresh-profile ready from state initialization, median | 3226.331 | 3239.155 |
| Warm native-frame readiness, median | 5.336 | 4.869 |
| Warm native-frame readiness, p95 | 7.708 | 7.033 |
| Warm native-frame readiness, p99/max | 9.476 | 11.308 |
| Poll-observed readiness, median | 10.309 | 10.339 |
| Source acknowledgement, median | 90.200 | 90.183 |
| Source acknowledgement, p99/max | 93.420 | 100.108 |

This comparison predates the retained-editor and hidden-viewport fixes below.
These small-site results do not establish a startup, memory or source-latency
improvement. Sampled private process-tree peaks stayed around 495–503 MiB.
The new application process peaked around 84–90 MiB versus 82–83 MiB previously.

A separate opt-in 4-pixel private marker observed actual browser-child pixels
through desktop readback: 21 warm browser-view samples, median 34.567 ms,
p95 44.756 ms, maximum 50.611 ms, no failed probes. This includes extra private
IPC, layout, compositor and readback costs; it measures neither physical photons
nor pure child scanout. It must not be conflated with the sub-16.7 ms native-frame
result. Normal application use has no probe or sampling timer.

The final isolated probe repeated 21 warm browser-view observations: median
56.630 ms, p95 124.885 ms and maximum 144.890 ms, with no reported probe errors.
This includes expensive desktop readback and is not a measured presentation
improvement over the earlier probe. The final corpus tables below use no pixel
probe; their native-frame timings must remain separate from these observations.

PNG capture measured 43.047 ms median and 120.915 ms maximum across 31 samples.
Capture now allows one active request and one latest pending refresh. Separate
GPU readback, PNG encode/decode and texture-upload timings have not been isolated.
DirectComposition interoperation is not adopted without an accuracy/accessibility
prototype and a comparable measurement; replacing it with custom shaders would
not address the measured source and IPC costs.

## Compiler and allocator experiments

Clean target directories, warm package/OS caches; incremental means touching the
harness entry point, not an incremental rebuild of the complete Rune dependency
graph. PGO trains the source corpus, not interactive GUI workloads.

| Configuration | Clean seconds | Entry-point rebuild seconds | Executable bytes |
| --- | ---: | ---: | ---: |
| Standard release | 53.77 | 4.33 | 1211904 |
| ThinLTO | 55.92 | 15.48 | 1206784 |
| Full LTO, one codegen unit | 59.67 | 22.39 | 1263104 |
| One codegen unit | 50.13 | 5.35 | 1212416 |
| mimalloc | 61.01 | 4.96 | 1328640 |
| PGO instrumented | 64.15 | 3.99 | 3032576 |
| PGO optimized | 51.70 | 3.69 | 1103360 |

Thin/full LTO did not improve this workload consistently and increased rebuild
time. PGO improved some parsing cases but not all operations and reported
untrained functions; it is not a production GUI performance claim. mimalloc
showed substantial isolated allocation gains. The hardened whole-application
candidate did not establish a consistent typing gain in a 1 MiB stylesheet and
hit the profiling deadline; a later system-allocator/no-syntax diagnostic also
hit that deadline. Investigation found the harness inserted invisible spaces at
EOF, then waited for changed pixels. The corrected harness inserts visible
comments at the first line. Those earlier timeouts are not allocator failures
or measured multi-second input latency. The
application dependency and experimental allocator switch were removed.

## Native editor layout investigation

Opt-in `instrumentation` uses Rune's CPU phase and Rust allocation counters.
Eight visible first-line comment insertions in a 1 MiB ASCII stylesheet showed
349.584 ms median edit-to-native-frame latency (maximum 356.800 ms). In those
sample-associated frames, text layout consumed 316.831 ms median CPU time;
turning off syntax highlighting in a separate diagnostic did not remove the
large delay. Rune Kit's existing 128 KiB highlight cap already applies to that
document; this diagnostic does not measure incremental highlighting. CPU phase
measurements isolate native layout rather than HTML parsing or WebView2.

Rune's pinned `TextSpec::by_paragraph` excludes unwrapped inputs, so the editor
reshapes a complete document after each edit. A focused experiment reused its
existing paragraph layout without enabling word wrap: median latency fell to
53.522 ms (maximum 54.436 ms), with text layout at 23.810 ms median CPU time.
These are eight instrumented samples, not hardware keyboard-to-photon timings.
Inclusive phase measurements overlap and must not be summed.
Median Rust allocation traffic in the text phase fell from 66,718,170 to
8,773,567 bytes per sampled frame. These counters measure allocated bytes,
not peak resident memory, and exclude native/browser allocations.

The regression suite checks long unwrapped lines, exact UTF-8 line offsets,
mixed-direction text, geometry at 1x/2x and undo/redo after newline insertions.
Redaction, truncation and other exclusion guards remain intact.
A separate per-line gutter experiment measured
58.026 ms median and provided no benefit, so it was rejected. Enabling word wrap
instead also failed to help overall: it triggered full-document gutter measuring.
The normal wrapping preference and syntax highlighting remain unchanged.

`scripts/prepare-rune.py` materializes the exact pinned MIT dependency and this
guarded patch in an ignored directory, retaining upstream notices. It can also
prepare the baseline for A/B builds. No upstream source is relabelled as original
Webryft code or added to language statistics. Full editor latency below 16.7 ms
for large documents is not established by these results.

### Retained Code editor

The expanded normal-release corpus identified a separate switching bottleneck:
the workspace removed the Code editor in Design/Live and mounted it under a
different path in Split. This discarded retained paragraph layouts and scroll
state. The 16 MiB HTML workload timed out after repeatedly spending 16–18 seconds
returning to the source pane. Its failed-run diagnostics are retained; no partial
run is included in completed-run percentiles.

The workspace now uses one stable Rune Kit split-pane hierarchy across all four
views. A memo keyed by the complete `TextEdit`, document name, syntax, theme,
wrapping and height reuses the editor when its inputs are unchanged. Collapsed
panes remain mounted with zero opacity and disabled focus; the divider is active
only in Split. This retains native layout and scrolling without hidden typing
or an application polling timer. Only the active document's editor is retained.
The regression checks actual visibility, scroll offsets, selection, hidden input
isolation and resumed editing/undo after returning to Code.

The retained-pane experiment also exposed hidden browser resizes: a collapsed
canvas sent zero-width bounds, causing large documents to reflow while hidden.
Code now preserves the last canvas bounds. The renderer rejects degenerate
viewport changes while hiding its controller and starts prewarming at 1024×768
until a real canvas layout arrives. A real-browser regression verifies that
hiding with zero bounds preserves `innerWidth`. Security settings are unchanged.

### Release corpus before viewport-based input filling

The `engineering-release-*` runs use the four-worker asset queue, retained
source pane and preserved browser viewport, before the input-fill change below.
Each workload has one fresh-profile
run: 28 warm switches and eight sequential source updates for HTML, or eight
visible first-line edits for CSS/JavaScript. These are scripted inputs, not
hardware input-to-photon measurements. The raw summary includes median, p95,
p99, maximum, frame distributions, startup and sampled private memory.

| HTML source | Warm native median | p95 | p99/max | Source acknowledgement median |
| --- | ---: | ---: | ---: | ---: |
| 10 KiB | 5.813 | 9.792 | 14.588 | 90.310 |
| 100 KiB | 10.980 | 24.400 | 78.054 | 90.422 |
| 1 MiB | 7.459 | 15.684 | 16.105 | 165.799 |
| 5 MiB | 31.917 | 70.116 | 110.955 | 931.962 |
| 16 MiB | 64.946 | 82.628 | 86.117 | 2658.969 |

The pre-retention candidate measured 388.20 ms median warm switching at 1 MiB;
the final run measured 7.459 ms. These are sequential prototype measurements,
not the same-binary paired oracle used for source operations. The 16 MiB workload
now completes within the unchanged profiling deadline. This does not establish
the 16.7 ms target for all document sizes or browser-child presentation.

| Source size | CSS typing median / p95/max | JavaScript typing median / p95/max |
| --- | ---: | ---: |
| 10 KiB | 4.986 / 5.827 | 5.125 / 5.926 |
| 100 KiB | 27.467 / 47.635 | 20.296 / 21.860 |
| 1 MiB | 62.079 / 84.126 | 66.267 / 95.008 |
| 5 MiB | 175.134 / 178.874 | 241.771 / 352.725 |
| 16 MiB | 654.380 / 920.731 | 677.704 / 704.421 |

These eight-sample tails have weak resolution. Large-file typing still exceeds
the frame budget. Fresh-profile launch-to-ready ranged from about 0.29 seconds
for small JavaScript to 49.08 seconds for 16 MiB HTML; OS caches were warm.
The 16 MiB HTML run sampled approximately 3,004 MiB application private memory
and 7,503 MiB process-tree private memory. Retaining editor layouts improves
switching but does not solve large-document memory use, initial shaping or full
browser reconciliation. No overall low-memory or fast-cold-start claim follows.

All 20 final corpus workloads completed. Dense pages use very long source lines,
so their native editor painting/layout costs remain visible during switching.

| Website workload | Warm native median | p95 | p99/max |
| --- | ---: | ---: | ---: |
| 1,000 elements | 5.112 | 8.142 | 8.701 |
| 10,000 elements | 34.220 | 74.744 | 75.684 |
| 50,000 elements | 170.219 | 413.035 | 481.611 |
| 96 local SVG images | 5.035 | 7.344 | 10.046 |
| 30,000 JavaScript functions | 13.188 | 36.348 | 48.621 |

### Offscreen input-fill investigation

The early 16 MiB CSS idle trial consumed about 76% of one CPU core after startup.
Its presentation flags only reflected initial setup, so it is not a controlled
steady-idle comparison. Subsequent diagnostics explain the work: an instrumented
native trace recorded 1,588 drawn frames over about 19.4 seconds after the first
eight seconds. Median update/encode time was 7.383/0.618 ms. Commit/layout CPU was
zero in that interval; painting consumed about 6.73 CPU seconds. Rune's motion
trace attributed every one of its 1,155 sampled animation frames to `text-fill`.
These diagnostics are separate runs with their own overhead.

Removing a hidden canvas callback did not materially help and was reverted.
GPU-first startup also left high CPU use; no global GPU policy change was kept.
Rune's input fill path continued shaping every offscreen paragraph, whereas its
read-only line path already limited filling to the visible range and one viewport
of margin. Unwrapped inputs now use that existing bounded path. Visible rows are
shaped synchronously before caret/glyph painting. Wrapped inputs retain their
existing fill policy; animation and reduced-motion preferences are unchanged.

A 20,000-line headless regression failed to settle before the change and passes
afterward. It checks a far-scrolled Arabic/Japanese/emoji line against an
independently rendered line at 1x/2x, exact byte offsets, Ctrl+Home/Ctrl+End and
unchanged source. The existing Unicode newline/undo/redo tests also pass.
Use `prepare-rune.py --eager-input-fill` to reproduce unwrapped paragraph reuse
with the previous offscreen fill policy; `--baseline` restores both original paths.

Idle harness validation now rejects hidden/minimized windows or changed bounds
during each interval and refuses to reuse result files. Earlier sample files and
cleanup failures remain explicitly identified in the evidence manifest. A
privacy-safe opt-in `WEBRYFT_TRACE_CLOSE` log records close decisions and shutdown
stages, without filenames or document contents. A timed authoring replay once
left an inserted paragraph after Undo; its unchanged isolated rerun and the
subsequent complete verifier passed. No exact-source assertion was relaxed.

An earlier post-fill trial completed eight workloads before a visibility rejection.
Those results remain separate from the final corpus. The final harness discovers
the native window by PID and title using `EnumWindows`, checks visibility,
minimized state and bounds, retains process handles, and isolates Rune state
under a fresh `RUNE_DIRS_ROOT`. Failed attempts are recorded and excluded. Website
workloads use the first valid run from at most three visibility retries, with
unchanged timeouts and sample assertions; runs are not selected by latency.

### Final isolated native corpus

All 20 `engineering-lazy-native-*` workloads completed. Each HTML run contributes
28 warm switches and eight source acknowledgements; each CSS/JavaScript run has
eight visible edits. HTML fixtures stop at an element boundary below the target
size, and code fixtures stop at a complete line. These are size buckets rather
than an assertion that every file has exactly the target byte count.

| HTML bucket | Native median | p95 | p99/max | Source acknowledgement median |
| --- | ---: | ---: | ---: | ---: |
| 10 KiB | 5.862 | 11.494 | 13.642 | 90.150 |
| 100 KiB | 6.614 | 8.445 | 8.753 | 98.571 |
| 1 MiB | 9.329 | 14.690 | 17.143 | 180.163 |
| 5 MiB | 20.685 | 28.876 | 30.384 | 880.030 |
| 16 MiB | 59.982 | 192.704 | 193.956 | 2830.486 |

| Code bucket | CSS typing median / p95/max | JavaScript typing median / p95/max |
| --- | ---: | ---: |
| 10 KiB | 5.608 / 8.080 | 4.733 / 5.808 |
| 100 KiB | 19.865 / 25.065 | 27.567 / 34.125 |
| 1 MiB | 53.423 / 63.389 | 120.518 / 172.998 |
| 5 MiB | 186.945 / 238.645 | 210.934 / 221.076 |
| 16 MiB | 533.339 / 542.220 | 632.021 / 639.722 |

The 1,000/10,000/50,000-element pages measured 9.608/45.133/192.934 ms median
native switching, with maxima 19.611/163.971/1038.648 ms. The 96-image page measured
6.670 ms median and 15.928 ms maximum; the script-heavy page measured 6.187 ms
median and 19.845 ms maximum. These are single runs with weak tail resolution.
Current-source 16.7 ms switching at every size is not established.

Warm-cache launch-to-ready ranged from 0.381 seconds for small CSS to 35.608
seconds for 16 MiB HTML. The latter sampled approximately 2,998 MiB application
private memory and 7,233 MiB process-tree private memory. Large-file memory,
initial shaping and full reconciliation remain substantial costs. Runtime state
is isolated in these final runs; comparisons with earlier startup trials are not
strictly paired. This pass does not establish a universal startup/memory gain.

### Completed idle checks

Each selected run checks a visible, non-minimized 1320x850 native window and
graceful close, after seven seconds of startup settling and three seconds after
verified positioning. Four approximately three-second intervals measure process
CPU deltas. No profiling polling timer runs, and source-field focus is not forced.

| Offline workload | Tree CPU median / maximum (% of one core) | App / tree private peak MiB |
| --- | ---: | ---: |
| Code | 0.113 / 0.503 | 70.8 / 285.1 |
| Design | 0.000 / 0.986 | 77.9 / 403.6 |
| Split | 0.452 / 0.984 | 77.6 / 386.9 |
| Live | 0.000 / 2.010 | 78.8 / 411.7 |
| 16 MiB CSS, Code | 0.000 / 0.000 | 331.5 / 331.5 |

All sampled per-engine GPU counters were zero, at their coarse resolution. These
short observations do not prove zero power use or all-day idle behavior. Rejected
visibility attempts and earlier close failures remain in the evidence manifest.
No production animation or security protection was disabled to obtain them.

## Validation checkpoint

The implementation commit `cf39cfe` passed all four Windows CI runs (push and PR,
Rust and Rune). It contains 18 root-workspace tests and 52 Rune tests, the native
96-image fidelity check, eighteen headless PNG/element-tree cases, six actual
authoring/workspace captures and the Windows caption/frame checks. Local strict
Clippy passed both normal and `instrumentation` configurations. The strengthened
far-line keyboard/geometry test also passed locally. Later revisions are checked
independently; consult the exact-head checks on PR #1 instead of reusing these
historical results. Final Home, dark Code and 2x light Code screenshots were
also rendered locally without layout warnings and visually inspected.

## Library evaluation and limits

The nine requested repositories are cloned separately under the ignored
`.references/performance` directory. Benchmarked Cargo dependencies are pinned
by the harness lockfile, which may differ from reference repository HEADs.

| Library | Result and decision |
| --- | --- |
| tree-sitter (MIT) | C incremental HTML parsing substantially beats its full parse, but full parsing was slower than the existing tokenizer. Retain conservative source-preserving analysis; do not adopt AST serialization. |
| memchr (MIT/Apache-2.0) | SIMD newline scans improved the isolated large-buffer scan; used for formatter line indexing. |
| simdutf (MIT/Apache-2.0) | Faster bulk conversion, but little gain over a properly preallocated COM string; experimental adapter removed. |
| Ropey (MIT) | Persistent snapshots adopted; existing Rune String reconciliation cost is explicitly included above. |
| ripgrep libraries (MIT/Unlicense) | Rich search semantics; slower than the trivial fixed-line search in this corpus. No unused application dependency added. |
| Rayon (MIT/Apache-2.0) | Four threads improved eight independent parses, but adding a pool for a single active document is not justified. |
| mimalloc (MIT) | Isolated gains did not establish a consistent whole-application benefit. Application allocator remains unchanged. |
| libgit2 (GPL-2.0 with linking exception) | In-process status beats spawning Git in the 1,000-file corpus. Evaluated in isolation, not linked as an unused application feature. |
| Lightning CSS (MPL-2.0) | Parsing evaluated; serialization cannot replace byte-preserving visual edits. No unrelated source rewriting adopted. |

Windows ETW CPU-stack capture was attempted with `wpr -start GeneralProfile
-filemode`, but policy rejected profiling with `0xc5585011`. No successful ETW
trace or symbolized CPU flamegraph is claimed. Idle process/GPU counter sampling
and operation/allocation measurements are separate evidence. Full cold-disk
startup, all GPU stages and a complete multi-document rapid-input matrix remain
separate validation items, not inferred improvements.

Reproduction entry points: `scripts/profile-compiler.ps1`,
`scripts/profile-views.ps1`, `scripts/profile-corpus.ps1`, `scripts/profile-idle.ps1` and
`scripts/generate-performance-fixtures.py`. Keep GUI workloads and CPU timing
runs separate from compilation. Preserve raw samples and report failed probes.
