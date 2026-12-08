# Rune and WebView2 validation checkpoint

Local Windows validation, 2026-12-08. This is a migration checkpoint, not a
claim of complete Dreamweaver/Expression Web parity or a visual-quality score.

## Automated checks

- Root workspace: formatting, compilation, Clippy with warnings denied, all ten
  tests and the preserved `websmith-app` release build passed with Rust 1.99.1.
- Rune: `scripts/verify-rune.ps1` passed with pinned Rust 1.99.1. It runs
  formatting, all-target compilation, strict Clippy, eighteen application tests,
  release, eleven headless PNG/JSON captures and the native authoring verifier.
- All eleven headless element trees have empty warnings lists. Native screenshots
  were also captured at 760x560, 1320x850 and 1600x1000 in dark/light themes.
- Real WebView2 tests verify local CSS/SVG loading, metadata/title, table spans,
  video controls, source-linked selection, text edits, unsaved stylesheet
  responses, Live script execution, 200% rasterization and rapid navigation.
- The actual Rune desktop window replays heading text/color edits, save,
  undo/redo and all four view switches. The saved HTML matches the expected
  UTF-8 bytes exactly; the external stylesheet remains byte-for-byte unchanged.
- No tests are disabled or ignored. Win32/COM unsafe code is isolated in the
  renderer's private Windows module; the Rune application still forbids it.

The application tests also cover queued native dialog cancellation, dirty-close
protection, background-save document identity, disk conflicts, recovery locking,
virtualized large directories and keyboard command-palette activation.

## Visual inspection and corrections

The native release application was compiled, launched and inspected. Captures
show the actual WebView2 website in Rune's workspace; headless canvas placeholders
are not used as browser-rendering evidence. Final dark/light, compact, Split and
post-edit captures were reviewed. Source tabs, controls, inspector fields and
browser bounds retain the existing design tokens and reduced-motion policy.

Corrections found through actual interaction included stale navigation failures,
old preview requests falling back to disk HTML, selection refreshes replacing
property drafts/caret selections, startup reads queued before the wake callback,
unsupported SVG bytes passed to the Windows app-icon API, and idle capture
phases failing to advance to GPU readback. Regression tests and the real desktop
workflow exercise these paths. Capture tooling uses temporary keyed wakes only
while export is outstanding; ordinary idle editing does not poll for screenshots.

The first CI runs exposed an additional harness issue: the runner desktop could
prevent a first presented frame, so native replay never started even though
offscreen capture succeeded. CI now launches its real native windows on a private
Win32 desktop, a path verified locally with the same workflow. Replay completion
is required explicitly; input and exact-byte assertions are retained.
The elevated hosted runner then exposed WebView2's documented custom-desktop
broker limitation (`ERROR_INVALID_WINDOW_HANDLE`). Filtering and normal-user
policy tokens still retained the UAC-disabled runner's elevation flag; the
assertion caught both configurations. Hosted CI now creates a temporary standard
account for native captures, verifies non-elevation and restores its test access
grants before removing the account. Local private-desktop replay uses the current
user's normal-user policy token. These test-only changes retain the browser
sandbox, native input replay and exact-byte checks.
The CI account receives scoped access to the session object namespace and
Chromium's startup mutex at medium integrity, verified under impersonation.
Original access rules and the mutex label are restored after each window.
Browser initialization errors identify their stage and failed runs preserve
browser logs; these diagnostics do not alter authored page behavior.
CI then exposed Rune's CPU-first replay limitation: software-only runners stay
on the CPU, while this pinned revision starts the replay clock on GPU acquisition.
Only the scripted native case forces GPU startup. The non-scripted native matrix
still exercises the adaptive default; replay completion and exact-byte checks
remain mandatory.

![Actual Split workspace](images/rune-webview-split.png)
![Actual light Design workspace](images/rune-webview-design-light.png)
![Actual text and CSS authoring result](images/rune-webview-authoring.png)

Artifacts are under `experimental/rune/artifacts/`. CI uploads the native
browser images, workspace images, element trees, workflow logs and evidence JSON.

## Performance scope

The 2026-12-08 release welcome-window sample observed 80.73 MiB working set,
62.55 MiB private memory and 234.375 ms of process CPU over 10.019 seconds after
a five-second warmup (2.339% of one logical CPU). Window-handle creation was
observed at 124.64 ms on Windows 10.0.26200 with 16 logical CPUs. WebView2 is
created lazily when a preview opens, so this sample measures the welcome process
only and excludes browser child processes. It is not a total authoring-workspace
memory figure, first-paint measurement or cold-start benchmark. The idle sample
does not demonstrate the near-zero CPU target.

Typing latency, frame pacing, current browser-process memory and comparable
editor benchmarks remain measurement gates. No 60-144 Hz, near-zero-idle or
9/10 quality guarantee is inferred from screenshots or this scoped sample.

## Remaining gates

See [authoring limits](authoring.md), [feature checklist](../FEATURE_PARITY.md)
and [migration gates](rune-migration.md). External CSS rule/selector design,
structural table tools, dynamic Live DOM editing, language services, terminal,
Git, full docking, printing and exhaustive syllabus coverage remain open.
The stable frontend remains available and PR #1 stays draft. CI must be checked
against the exact published head independently of these local results.
