# Rune and WebView2 validation checkpoint

The [2026-12-10 performance checkpoint](performance-engineering.md#validation-checkpoint)
records subsequent tests, measurements and unresolved benchmark conditions.
The December 9 results below remain historical evidence for their stated revision.

Local Windows validation, 2026-12-09. This is a migration checkpoint, not a
claim of complete Dreamweaver/Expression Web parity or a visual-quality score.

## Automated checks

- Root workspace: formatting, compilation, Clippy with warnings denied, all eleven
  tests and the preserved `websmith-app` release build passed with Rust 1.99.1.
- Rune: `scripts/verify-rune.ps1` passed with pinned Rust 1.99.1. It runs
  formatting, all-target compilation, strict Clippy, thirty-nine application tests,
  release, eighteen headless PNG/JSON captures, six native authoring/workspace
  cases and the native Windows frame verifier.
- All eighteen headless element trees have empty warnings lists; the script fails
  on layout warnings. Native screenshots
  were also captured at 760x560, 1320x850 and 1600x1000 in dark/light themes.
- Real WebView2 tests verify local CSS/SVG loading, metadata/title, table spans,
  video controls, source-linked selection, text edits, unsaved stylesheet
  responses, Live script execution, 200% rasterization and rapid navigation.
- Retained-controller tests assert two navigations across patches/mode changes,
  a shared environment, exact scroll/caret/form preservation, stable DOM identity,
  one Live script execution and isolation of editing bindings from page JavaScript.
  Passive synchronization preserves the user's tool choice and source caret.
  Continued visual typing survives an older source echo, republishes the newer
  draft and preserves its caret. Leaving an active visual edit waits for the
  final source acknowledgement; stale acknowledgements cannot change the view.
- The actual Rune desktop window replays heading text/color edits, save,
  undo/redo, a configured 4×3 table with caption/row/column headers, Insert/Format
  actions and all four view switches. The saved HTML matches the expected
  UTF-8 bytes exactly; the external stylesheet remains byte-for-byte unchanged.
- No tests are disabled or ignored. Win32/COM unsafe code is isolated in the
  renderer's private Windows module; the Rune application still forbids it.

The application tests also cover queued native dialog cancellation, dirty-close
protection, background-save document identity, disk conflicts, recovery locking,
virtualized large directories and keyboard command-palette activation.
New regression coverage includes native media picking, encoded relative URLs,
stale-picker fencing, source-preserving context deletion/undo, Insert/Format
undo, raw-content formatting preservation and real WebView2 right-click/edit IPC.
Insertion regressions cover bounded table sizes, escaped text/URLs, media
accessibility, single-line confirmation/list newlines, compact menu routing,
cancel, source/caret/selection fences and one undo across Code/Design/Split.

Discord coverage adds native Settings switches, default-private filenames,
mode/language/logo/timestamp payloads, background-only IPC, update deduplication,
exam/off blocking, stale-handshake suppression, reconnection across an actual
local pipe-server restart, clear on shutdown, incoming ping handling and bounded
silent/oversized peer rejection. Tests use isolated pipe names and never connect
to a user's Discord session. Headless/isolated windows never start presence.

The explicit live release smoke check passed against the running Discord client:
activity metadata, the logo asset, Code/HTML, a session timestamp, heartbeat
and activity clear were acknowledged. Initial 250 ms IPC deadlines rejected valid
300–450 ms live handshakes; the corrected one-second deadline passed while the
stalled-peer regression still enforces its existing two-second bound. See
[presence behavior](discord-presence.md). Dark/light and compact Settings captures
were inspected; tighter row spacing keeps all controls visible at 760x560.

## Visual inspection and corrections

The native release application was compiled, launched and inspected. Captures
show the actual WebView2 website in Rune's workspace; headless canvas placeholders
are not used as browser-rendering evidence. Final dark/light, compact, Split and
post-edit captures were reviewed. Source tabs, controls, inspector fields and
browser bounds retain the existing design tokens and reduced-motion policy.
The user's open Dreamweaver window was inspected as a layout reference. The new
interface independently implements compact icon Insert/Properties tools and direct
canvas actions. The duplicate open-document list, file metadata panel, DOM tree,
footer slogan and routine status/encoding text were removed. Home is empty on
startup; fixtures are loaded only by explicit test/CLI arguments. Screenshot review
caught empty explorers wasting space and narrow fields wrapping; explorers now
appear for open folders and compact property fields scroll on one line.
The actual native canvas context menu was inspected after delivering Win32
secondary-button messages to WebView2's render widget. This also caught a capture
bug: Rune overlays deliberately hide the browser HWND, so overlay captures must
use retained browser pixels rather than recapture a hidden controller. The
corrected capture shows the native Rune menu over the website. Desktop pointer
injection was unreliable in this session; this check used native window messages.

The integrated title bar replaces the separate Windows caption, keeps menu input
independent of drag regions and reserves Rune's caption-control insets. The visible
command-search button is removed; keyboard palette activation remains tested.
`scripts/verify-chrome.ps1` launches an isolated clean document, checks native
HTCAPTION/HTCLIENT/HTMAXBUTTON hit tests, verifies zero extra top-caption offset,
and exercises OS maximize/restore/minimize before closing cleanly. Its PrintWindow
capture verifies the actual OS frame. Table dialogs were inspected in dark/light,
760x560 and 200% captures; a real WebView2 capture verifies modal airspace handling.

![Actual integrated Windows title bar](images/rune-titlebar-native.png)
![Actual native table insertion](images/rune-insert-table-native.png)
![Light table insertion](images/rune-insert-table-light.png)

Corrections found through actual interaction included stale navigation failures,
old preview requests falling back to disk HTML, selection refreshes replacing
property drafts/caret selections, startup reads queued before the wake callback,
unsupported SVG bytes passed to the Windows app-icon API, and idle capture
phases failing to advance to GPU readback. Regression tests and the real desktop
workflow exercise these paths. Capture tooling uses temporary keyed wakes only
while export is outstanding; ordinary idle editing does not poll for screenshots.

CI exposed a native replay startup issue in the pinned Rune revision: software-only
runners stay on its CPU renderer, while the replay clock starts on GPU acquisition.
Only the scripted cases select GPU startup; the four other native captures retain
the adaptive default. Native tests run on the caller's desktop with separate
browser profiles and require completed replay plus exact saved-source bytes.
Browser initialization errors identify their stage, and failed captures retain
browser startup logs. The harness restores its environment after each case.

The new menu/dialog replay exposed a second consequence on CI: WARP can block
after GPU acquisition while compiling initial pipelines, and Rune's native replay
batches all elapsed inputs before rebuilding the view. This reproduced locally
with `WGPU_ADAPTER_NAME=Microsoft Basic Render Driver`: an early menu/dialog click
targeted a node that had not mounted. Scripted input now follows a startup warmup,
with explicit frame gaps before newly mounted menu/dialog targets. Native
`await-key` is unsupported in the pinned framework. Assertions, replay-completion
requirements, exact-byte comparisons and the existing timeout remain enforced.
The corrected menu capture, full authoring workflow and Windows frame verifier
passed locally on that explicitly selected software GPU.

![Actual Split workspace](images/rune-webview-split.png)
![Actual light Design workspace](images/rune-webview-design-light.png)
![Actual text and CSS authoring result](images/rune-webview-authoring.png)
![Actual native canvas context menu](images/rune-webview-context.png)

Artifacts are under `experimental/rune/artifacts/`. CI uploads the native
browser images, workspace images, element trees, workflow logs and evidence JSON.

## Performance scope

The current retained-controller measurements, methodology, raw sample summaries,
engine comparisons and remaining 16.7 ms/frame limits are recorded in
[view performance](performance-views.md). The following samples predate that
optimization and must not be read as measurements of the current build.

The 2026-12-08 release welcome-window sample observed 80.73 MiB working set,
62.55 MiB private memory and 234.375 ms of process CPU over 10.019 seconds after
a five-second warmup (2.339% of one logical CPU). Window-handle creation was
observed at 124.64 ms on Windows 10.0.26200 with 16 logical CPUs. WebView2 is
created lazily when a preview opens, so this sample measures the welcome process
only and excludes browser child processes. It is not a total authoring-workspace
memory figure, first-paint measurement or cold-start benchmark. The idle sample
does not demonstrate the near-zero CPU target.

A separate Split-workspace sample on the original fixture measured 349.18 MiB
combined private memory across Webryft and six WebView2 processes after a
five-second warmup. Their summed working sets were 502.73 MiB; this double-counts
shared pages and is not unique resident memory. No process CPU-counter increase
was observed during the 10.013-second idle interval. This is one local sample,
not an idle-CPU guarantee. The process breakdown is retained in
`experimental/rune/artifacts/authoring-performance.json`.

Typing latency, frame pacing, representative memory workloads and comparable
editor benchmarks remain measurement gates. No 60-144 Hz, near-zero-idle or
9/10 quality guarantee is inferred from screenshots or this scoped sample.

A 2026-12-09 release Home sample with Discord integration enabled observed
187.5 ms of total process CPU over 20.011 seconds (0.937% of one logical CPU),
76.28 MiB working set and 56.18 MiB private memory. This single local sample
includes the native UI and presence worker, excludes the external Discord process
and has no website canvas active. It is not an isolated worker benchmark or an
idle-CPU guarantee. Raw observations remain in
`experimental/rune/artifacts/discord-idle-performance.json`.

## Remaining gates

See [authoring limits](authoring.md), [feature checklist](../FEATURE_PARITY.md)
and [migration gates](rune-migration.md). External CSS rule/selector design,
structural table tools, dynamic Live DOM editing, language services, terminal,
Git, full docking, printing and exhaustive syllabus coverage remain open.
The stable frontend remains available and PR #1 stays draft. CI must be checked
against the exact published head independently of these local results.
