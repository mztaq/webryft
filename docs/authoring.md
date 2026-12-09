# Native website authoring

Open an HTML file or project and choose Code, Design, Split or Live above the
document. Code uses Rune's editor. Design selects actual HTML elements and
supports double-click editing of simple text. Split keeps source and the website
visible together; unsaved source changes prepare on a background worker after
75 ms of quiet, capped at 150 ms during continuous typing.
Live enables authored scripts and normal website interaction. Relative pages open
within the project; user-initiated external links use the system handler.

Design and Live retain separate WebView2 controllers sharing one environment.
Opening HTML prewarms Design even in Code; Live scripts first run only when Live
is explicitly selected. Switching a synchronized document changes visibility and
bounds without navigation. Ordinary HTML and CSS edits patch the retained DOM
and stylesheets. Revisions fence both background results and browser messages;
intermediate queued revisions are coalesced. See [measurements](performance-views.md).
If visual text is still being edited or synchronized, switching views first
flushes that draft to source. Older source echoes preserve newer typing and its
caret; ordinary synchronized view changes retain the immediate path.

Home is the default empty workspace; no example website opens automatically.
File contains Home, new-file and project actions. Document tabs are the sole open
document list; there is no duplicate list, document metadata panel or DOM tree.
The menus and Windows window controls share one native title bar. Its empty
space drags the window; snap layouts, resizing and the system window menu remain
available. Command search is available through Ctrl+Shift+P without a toolbar button.

Select directly in the website. Double-click simple text to edit it in place,
or right-click for Edit text, Properties, Edit source, Insert paragraph after,
Select parent, Duplicate and Delete. The compact Properties tab edits a selected
element's text, standard attributes and inline CSS. Browser selection also selects
its opening source tag. CSS field values are read from WebView2. Fields apply explicitly;
each operation is one source undo transaction. Save uses the existing conflict-
aware atomic writer. Preview IDs and editing decorations are never saved.

The Insert button opens an icon catalogue; the Insert menu exposes the same
actions for headings, paragraphs, links, lists, tables, divisions, sections,
rules, breaks, forms, fields, buttons and local image/audio/video files. Code
inserts at the caret; Design/Split inserts after the selected element or at the
end of an explicit body. Media uses the native file picker and relative encoded
URLs, requires a saved document and files inside its folder, and rejects a
changed document/selection while the picker was open. Insertion dialogs retain
the document, source, editing mode and selection until confirmation; cancellation
does not touch source.

Table insertion has a clickable size grid, editable row/column counts, optional
caption and header-row/header-column switches. Rows include the header. The
result uses standard `table`, `thead`, `tbody`, `tr`, `th scope` and `td` markup;
the limits are 100 rows, 30 columns and 2,000 cells. Existing table merge/split,
row/column editing and dimensions remain source/Properties tasks.

Hyperlink/email dialogs accept text and destination; hyperlinks can open a new
tab with `noopener noreferrer`. Lists accept one item per line and can be bulleted
or numbered. Images request alternative text or an explicit decorative choice;
media sources remain editable after the native picker. Forms expose action and
GET/POST; text fields expose label/name/required, and buttons expose text/type.
Text and attributes are escaped; these forms reject script/data/file URL schemes.
Enter confirms single-line forms; Enter adds a line in lists. Escape cancels.

Format code (toolbar, Edit menu or Alt+Shift+F) reindents HTML/CSS and pretty-prints
JSON offline as a single undo operation. HTML formatting preserves raw/preformatted
content, inline spacing, attributes and line endings; it does not rewrite embedded
JavaScript/CSS or expand minified tags. JavaScript formatting is not implemented.

Open a linked CSS file to edit its source in Split while retaining the last HTML
canvas. Open stylesheet buffers override disk bytes in the preview. Visual element
styles currently edit standard inline CSS in the HTML; the application activates
that HTML tab when applying such an operation. Selector/rule designer commands
for editing an external stylesheet are not yet implemented. Refresh reloads disk
assets after changes made outside Webryft.

Use the Properties panel's scroll area to reach all controls in compact windows.
The explorer yields space to the tools below 1100 points. Both retain the
existing theme and spring tokens; reduced motion follows the user's preference.

## Source-preservation limits

- Plain-text edits require an unambiguous leaf element. Nested markup, comments,
  raw script/style text and ambiguous unclosed elements require Code view.
- Visual attributes use a supported standard-attribute list. Duplicate attributes
  are rejected. CSS fallbacks with duplicate declarations require source editing.
- Structural deletion/duplication requires explicit balanced markup. Document
  roots and script/style blocks require Code view. Duplication rejects IDs to
  avoid invalid duplicate identifiers; it never rewrites unrelated source.
- Dynamic Live DOM editing and visual editing of script-generated nodes are pending.
- UTF-8 source documents retain the existing 16 MiB limit. Local preview assets
  are limited to 128 MiB each, with at most 64 simultaneous deferred requests.
- Ordinary source patches preserve browser scroll, unchanged element identity,
  form values, focused input selection and unchanged Live runtime subtrees. This
  is best effort when source removes/replaces a selected element or changes its
  defaults. Changing the document, Live scripts, base/meta markup or explicitly
  refreshing requires navigation and resets that browser session. Each mode
  family retains its own scroll/form state. There is no page-serialization fallback.
- Live runtime DOM remains a preview, not editable source. Script-generated
  elements are never serialized back into the document. Design's private editing
  API lives in an isolated JavaScript world; webpage messaging and host objects
  are disabled. Browser sandboxing, SmartScreen and GPU defaults are unchanged.
- Full CSS selector editing, table structure commands, publishing, LSP, terminal,
  Git and full Dreamweaver/Expression Web parity remain open.

## Reproducible verification

`scripts/verify-rune.ps1` runs all Rune checks and invokes
`scripts/verify-authoring.ps1`. The latter runs real WebView2 tests, captures
actual desktop windows, then replays Rune UI input to edit heading text/color,
save, undo/redo, a configured 4×3 table with caption/headers, Insert/Format actions
and switch through all views. It compares the resulting HTML
against an exact expected patch and checks the unrelated stylesheet is unchanged.
Tests work on temporary copies of the original MIT-licensed fixture in
`tests/fixtures/igcse-site`; user projects/history are not used.

The fixture covers syllabus website-authoring topics: metadata/title, external
CSS, heading/list structure, relative media and links, image alt/dimensions,
table headers/caption/rowspan/colspan, video controls, anchors and email links.
Browser assertions and UI workflow evidence cover distinct boundaries; this is
not Cambridge approval or a complete examination-suitability certification.
Print evidence, complete structural table commands and an exhaustive Paper 3
task inventory remain unchecked in the [feature checklist](../FEATURE_PARITY.md).

Headless Rune captures validate application layout and element trees. WebView2
is a native HWND, so headless placeholders are not website-rendering evidence.
The native capture path waits for browser pixels, decodes them through Rune's
image worker, then reads back the actual Rune GPU frame. Native browser captures,
workspace captures and workflow evidence are written to
`experimental/rune/artifacts/native` and uploaded by CI.

Native verification opens real windows on the caller's desktop. Replay must
report completion as well as match the saved bytes. The scripted case explicitly
selects GPU startup (`RUNE_CPU_FIRST=off`): the pinned Rune revision starts native
replay's clock on GPU acquisition, while its adaptive policy stays on the CPU on
software-only runners. The four non-scripted captures keep the default policy.
The harness restores the environment after each case and preserves browser logs
when a native capture fails.

Each captured window gets a separate browser data directory under `target/`, using
Microsoft's documented `WEBVIEW2_USER_DATA_FOLDER` override. Browser profiles are
excluded from visual artifacts and do not reuse personal browsing data.

Example (an actual window, isolated from personal history):

```powershell
experimental/rune/target/release/webryft.exe --isolated --project C:\site --open C:\site\index.html --view Split
```

`--capture-workspace FILE` captures and closes a real window after the browser
is ready. `--capture-after SECONDS` and `--select-element ID` support repeatable
inspection. The application icon's PNG is reproduced from its original SVG by
`cargo +1.99.1 run --manifest-path experimental/rune/Cargo.toml --release --example export_icon`.
