# Rune migration gates

Rune is the primary interface on `experiment/rune-native`. The root Iced
application remains buildable until the migration gates pass. Both frontends
show Webryft branding; internal legacy crate names are deliberately stable.

## Implemented

- Rust 1.99.1 pinned locally and in CI; one pinned Rune revision and all nine
  upstream patches; committed lockfiles for reproducible application builds.
- Original semantic dark/light palettes and Webryft logo; local Devicon and
  Lucide vectors, shared spring tokens and system/user reduced-motion support.
- Minimal Home catalogue, 43 formats, format search and recent history; File owns
  new/open/project actions, without a duplicate document list or metadata pane.
- Native queued file/folder/save dialogs; empty-folder static website creation.
- Background file reads, directory scans and writes. Virtualized directory rows.
- Rune Kit code editor: syntax colors, line numbers, native selection/clipboard,
  undo/redo, pairing, auto-indent, word wrap and horizontally scrolling tabs.
- Shared command catalogue for anchored Rune Kit menus and searchable palette.
- Integrated Rune title bar with native window controls, drag/resize/snap support;
  command palette retained on the keyboard without a search toolbar button.
- Resizable/collapsible Files and icon-based Insert/Properties tools. Ordinary
  HTML insertion at the source caret or visual sibling; native media picker.
- Native insertion forms for table dimensions/grid/caption/headers, hyperlinks,
  email, lists, media accessibility, forms, text fields and buttons. Source and
  selection fences, validation and one-step source undo apply across modes.
- Stable document IDs, dirty-tab and dirty-window confirmation, no-clobber
  Save As, atomic replacement, disk-conflict checks, BOM/newline preservation.
- Debounced recovery journal retains edited and last-saved source; exclusive
  writer lock; restoration on startup. Screenshot/tests never use user history.
- WebView2 native child canvas, Code/Design/Split/Live modes, asynchronous local
  resources and unsaved HTML/CSS responses. A CSS source tab can retain its HTML
  preview. Script execution is blocked in Design/Split and enabled in Live.
- Persistent Design/Live controllers in a shared WebView2 environment, background
  coalesced preparation, bounded debounce, context/revision-fenced batched IPC and
  incremental DOM/CSS synchronization. Warm view changes avoid navigation;
  unchanged browser state survives ordinary edits. [Measured limits](performance-views.md)
  include startup, switching, synchronization, frames, memory and isolated engines.
- Direct canvas selection/double-click text editing, native right-click menu,
  standard attributes/element CSS and balanced duplicate/delete patches through
  shared source undo. The browser DOM tree is deliberately removed.
- Offline conservative HTML/CSS indentation and JSON formatting with undo.
- Native Settings with background Discord Rich Presence, private filenames by
  default, exam-mode blocking, bounded IPC, reconnection and clear on shutdown.
- Original Cambridge-topic fixture and real browser/desktop authoring harness;
  exact source comparison, native captures and document revision fences.

## Remaining before replacing the stable frontend

- Complete keyboard and accessibility audit, recovery interruption tests and
  measured large-file limits. Current UTF-8 text limit is 16 MiB. Files that
  cannot be decoded as UTF-8 are rejected rather than silently transcoded.
- Full structural HTML transforms, external selector/rule designer, dynamic Live
  DOM editing and complete HTML toolbox dialogs. See docs/authoring.md for the
  conservative boundaries of the implemented source-preserving edits.
- Autocomplete, Emmet, LSP, integrated terminal, Git and project-wide search.
- Full transactional docking/persisted arrangements, frosted materials and
  additional animation/interaction coverage.
- Feature-by-feature Expression Web/Dreamweaver audit and exhaustive Cambridge
  task coverage, including print evidence and complete table structure commands.
- Broader cold-cache, large-file typing and frame-time measurements across
  hardware; full end-to-end switching below 16.7 ms remains a measurement gate.
  Local visual review and all relevant CI checks on every published PR head.

Save uses a sibling temporary file, flushes it, compares expected bytes, then
renames it over the original. Save As refuses an existing destination. Conflict
checking is optimistic: it does not provide a cross-process compare-and-swap
transaction. Symlink destinations are refused. Recovery writes after 600 ms of
quiet and flushes at quit; it cannot protect edits made immediately before a
crash. A second process does not share the recovery journal and reports the lock.

Run `scripts/verify-rune.ps1` for checks and screenshot/element-tree captures.
Keep the PR draft while any migration gate remains open.
