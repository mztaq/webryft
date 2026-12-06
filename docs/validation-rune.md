# Rune workspace validation checkpoint

Local Windows validation, 2026-12-06. This records a migration checkpoint,
not product completion or an unsupported visual-quality score.

## Automated checks

- Root legacy workspace: formatting, compilation, Clippy with warnings denied,
  tests and optimized `websmith-app` build passed using the installed Rust 1.96.0.
- Rune workspace: `scripts/verify-rune.ps1` passed using pinned Rust 1.99.1.
  This runs formatting, all-target compilation, Clippy with warnings denied,
  eleven tests, optimized build, eleven PNG captures and JSON-tree validation.
- No tests were disabled or ignored and no lint suppression was added.
- All eleven captured trees reported an empty Rune warnings list. The selected
  document tab exposes its selected state in the accessibility tree.

The application harness covers native menu routing, queued native dialog
cancellation, source input with app shortcuts, save followed by undo,
save-and-close cancellation/success, dirty-tab cancellation, stable document
identity during background saves, external disk conflicts, recovery locking
a 10,000-file directory with only a viewport of rows mounted, and palette
Enter-key behavior in both search and keyboard-focused results.

## Visual inspection

The actual Rune release renderer produced screenshots in dark/light themes,
at 760×560, 1000×700, 1320×850 and 1600×1000 points, including 2× display scale.
The welcome, source editor and command palette were inspected. Refinements
from that inspection increased the code font to 14 points, fixed narrow-sidebar
footer clipping, constrained palette height with scrolling results and aligned
the properties line count with the editor's trailing-newline behavior.

![Native dark welcome](images/rune-welcome-dark.png)
![Native dark editor](images/rune-editor-dark.png)
![Native light welcome](images/rune-welcome-light.png)
![Native light editor](images/rune-editor-light.png)

## Real-window measurement

`scripts/measure-rune.ps1` launched and closed the actual optimized desktop
window using isolated preferences. Host: Windows 10.0.26200, 16 logical CPUs.
After a five-second warmup, one 10.020-second idle sample observed:

| Metric | Observation |
| --- | --- |
| Native window handle first observed | 180.22 ms |
| Working set | 80.05 MiB |
| Private memory | 61.84 MiB |
| Process CPU used during idle sample | 93.75 ms |
| CPU as percentage of one logical core | 0.935% |

Window-handle creation is not first paint or a cold-cache startup benchmark.
These numbers are one local sample with no baseline editor comparison. They
do not establish typing latency, GPU frame pacing, 60–144 Hz behavior or a
near-zero-idle guarantee. Those remain measurement gates.

## Remaining gates

See FEATURE_PARITY.md and rune-migration.md. WebView2, visual HTML/CSS editing,
language services, terminal, Git, full docking and complete syllabus task
coverage remain open. The stable frontend stays available and the PR stays draft.
CI status must be checked against the exact pushed commit, independently of
this local validation record.
