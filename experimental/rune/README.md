# Webryft native Rune frontend

From the repository root, use Python 3.11+ and the pinned Rust toolchain:

```powershell
python scripts/prepare-rune.py
cargo +1.99.1 run --manifest-path experimental/rune/Cargo.toml
```

The preparation step reads the exact pinned Rune Git revision from the reference
clone or Cargo cache. If neither exists, it fetches that public revision. Generated
dependencies live in the ignored `.framework` directory. Sources and MIT notices
are preserved there; upstream dependencies are not added to Webryft's language
statistics. Subsequent preparation works offline with the existing Git source.

Focused patches reuse Rune's existing paragraph layout for unwrapped inputs and
its visible-line filling path with one viewport of prefetch. Offscreen paragraphs
keep compact runs until needed instead of keeping the window drawing to shape
the entire document. Visible lines are shaped before caret/glyph painting.
Wrapped inputs retain the upstream fill policy.
Redaction, truncation, embedded objects and other exclusion guards are retained.
No editor, undo, IME or rendering subsystem is replaced. Other Rune crates still
come from the same pinned Git source. `prepare-rune.py --baseline` prepares the
original behavior for A/B builds; run without that flag to restore the patches.

`scripts/verify-rune.ps1` prepares the dependency automatically, then checks
formatting, compilation, strict Clippy, tests, release builds, screenshot/tree
captures and actual WebView2 authoring workflows. See
[performance evidence](../../docs/performance-engineering.md) for scope and limits.

Optional `--features instrumentation` builds add Rune CPU phase and allocation
counters for profiling. Ordinary builds contain neither those counters nor their
counting allocator. Scripted benchmark polling is enabled only with
`--profile-views`; normal application use has no benchmark timer.

`WEBRYFT_PROFILE_IDLE_OUTPUT` records up to 4,096 native frames and writes them
at shutdown, without a sampling timer. Combine it with `instrumentation` for
phase/allocation data. `scripts/profile-idle.ps1 -TraceMotion` records Rune's
native animation causes; diagnostic traces are separate from normal idle runs.
