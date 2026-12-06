# Rune migration gates

Rune is the primary interface on `experiment/rune-native`. The root Iced
application remains buildable until the migration gates pass. Both frontends
show Webryft branding; internal legacy crate names are deliberately stable.

## Implemented

- Rust 1.99.1 pinned locally and in CI; one pinned Rune revision and all nine
  upstream patches; committed lockfiles for reproducible application builds.
- Original semantic dark/light palettes and Webryft logo; local Devicon and
  Lucide vectors, shared spring tokens and system/user reduced-motion support.
- Responsive welcome catalogue, 43 formats, format search and recent history.
- Native queued file/folder/save dialogs; empty-folder static website creation.
- Background file reads, directory scans and writes. Virtualized directory rows.
- Rune Kit code editor: syntax colors, line numbers, native selection/clipboard,
  undo/redo, pairing, auto-indent, word wrap and horizontally scrolling tabs.
- Shared command catalogue for anchored Rune Kit menus and searchable palette.
- Resizable/collapsible explorer and properties panes, document metadata and
  insertion of ordinary HTML at the source selection.
- Stable document IDs, dirty-tab and dirty-window confirmation, no-clobber
  Save As, atomic replacement, disk-conflict checks, BOM/newline preservation.
- Debounced recovery journal retains edited and last-saved source; exclusive
  writer lock; restoration on startup. Screenshot/tests never use user history.

## Remaining before replacing the stable frontend

- Complete keyboard and accessibility audit, recovery interruption tests and
  measured large-file limits. Current UTF-8 text limit is 16 MiB. Files that
  cannot be decoded as UTF-8 are rejected rather than silently transcoded.
- Full document-rendering and visual editing through WebView2. Code mode is
  functional; Design/Split/Live are not offered as pretend functionality.
- Source-preserving HTML/CSS transforms, DOM selection, stylesheet designer,
  visual element properties and complete HTML toolbox dialogs.
- Autocomplete, Emmet, LSP, integrated terminal, Git and project-wide search.
- Full transactional docking/persisted arrangements, frosted materials and
  additional animation/interaction coverage.
- Feature-by-feature Expression Web/Dreamweaver audit and Cambridge task fixtures.
- Cold/warm startup, idle CPU/memory, typing and frame timing measurements on
  documented hardware; local visual review; all relevant CI checks on the PR head.

Save uses a sibling temporary file, flushes it, compares expected bytes, then
renames it over the original. Save As refuses an existing destination. Conflict
checking is optimistic: it does not provide a cross-process compare-and-swap
transaction. Symlink destinations are refused. Recovery writes after 600 ms of
quiet and flushes at quit; it cannot protect edits made immediately before a
crash. A second process does not share the recovery journal and reports the lock.

Run `scripts/verify-rune.ps1` for checks and screenshot/element-tree captures.
Keep the PR draft while any migration gate remains open.
