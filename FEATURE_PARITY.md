# Feature parity checklist

Status reflects the Rune application on this branch, not the presence of a
crate, a label, or a planned panel. **Working** means implemented behavior;
**partial** identifies the boundary. Unchecked work remains a migration gate.
This is an initial researched inventory, not an exhaustive menu-by-menu audit.

## Source-authoring workspace

| Area / commands | Rune status | Evidence / remaining work |
| --- | --- | --- |
| File > New HTML/CSS and format catalogue | Working | 43 source formats, searchable names/extensions/categories; real source starters |
| File > New website | Working | HTML/CSS/JS files in an empty folder; refuses overwrites |
| File > Open file / Open project | Working | Queued native dialogs; background reads/scans; cancel tested |
| Recent files / projects | Working | Local welcome history; legacy project history import |
| File > Save / Save As | Working, conservative | Atomic replacement with last-read conflict check; Save As refuses existing paths |
| File > Close / application close | Working | Dirty confirmation, save-and-close and discard; stable document IDs |
| File > Save all, Revert, Print, Export | Pending | Add explicit command semantics and integration tests |
| Edit > Undo / Redo / clipboard / selection | Working | Native Rune editor; save preserves undo history |
| Edit > Preferences | Partial | Native Settings dialog for persistent themes, reduced motion, Discord and exam mode; full shortcut/editor preferences pending |
| Preferences > Settings / Discord / exam mode | Working, bounded | Native Rune switches; background Rich Presence, default-private filenames, clear/reconnect and exam-mode IPC blocking; exam mode currently governs this integration |
| View > Code | Working | Native syntax colors, line numbers, bracket pairing, indentation and word wrap |
| View > Design / Split / Live / Inspect | Working on Windows, bounded | Retained WebView2 canvases/shared environment; incremental HTML/CSS sync; isolated edit IPC; Live scripts; source/DOM selection; limits in docs/authoring.md and measured performance in docs/performance-views.md |
| View > Zoom, rulers, guides, visual aids | Pending | Match visual-document controls independently |
| Insert > headings, paragraph, link, image, table | Working, bounded | Shared icon panel/menu; native table grid/count/caption/header, link text/target and image alt/decorative dialogs; source caret or visual sibling insertion; native local-media picker |
| Insert > anchors, lists, forms, audio/video, semantic structure | Partial | Native list/email/form-action/field/button/media options; div/section, breaks and rules; dedicated anchors and full form designer pending |
| Canvas > right-click actions | Working, bounded | Direct text edit, source, properties, insert, parent selection, duplicate/delete; balanced source patches and undo; duplicate IDs rejected |
| Format / Modify > text, lists, attributes, page properties | Partial | Source-preserving leaf text/standard attributes/element CSS; structural list and page-property dialogs pending |
| Table > rows/columns, merge/split, header, caption, dimensions | Partial | New-table grid/counts, captions and scoped row/column headers implemented; existing-table structure, merge/split and dimensions pending |
| Find > document/project search and replace | Pending | Format and command search do not count as source search |
| Edit > Format code | Partial | Offline HTML/CSS reindent and JSON pretty print, one undo group; raw/embedded content preserved; JavaScript/minified markup formatting pending |
| Tools > validate, accessibility, links, spellcheck | Pending | Diagnostics and fixture coverage |
| Site > local folders | Partial | Virtual directory rows and parent navigation; create/rename/delete file operations pending |
| Site > publishing, server settings, sync, reports, import/export | Pending | No network publishing or credential handling implemented |
| Data View / dynamic page tools | Pending applicability audit | Preserve authored server code; do not bundle legacy proprietary runtimes |
| Panels > Files / Insert / element properties | Working | Compact icon tools, resizable panes; duplicate document lists and file metadata removed |
| Panels > CSS, DOM, assets, snippets, Git, results | Partial | Direct canvas source selection, attributes and inline CSS; DOM tree deliberately removed; external selector designer/assets/Git/results pending |
| Window > document tabs / panel visibility / resize | Working | Scrolling tabs, dirty indicators, panel controls and keyboard resizing |
| Window > transactional docking / saved layouts / floating groups | Pending | Split panes alone do not constitute docking parity |
| Help > offline documentation, shortcuts, about, licenses | Partial | Repository docs and asset notices; in-app help pending |
| Coding > autocomplete, Emmet, LSP, folding, multicursor, refactoring | Pending | Syntax highlighting is not language-service integration |
| Integrated terminal / Git | Pending | Neither is a placeholder panel in the current UI |
| Recovery | Working with limits | Debounced local journal, exclusive writer lock, original baseline retained; interruption testing remains |
| Design / animation | Partial | Original themes, SVGs, spring controls, Rune Kit overlays, reduced motion; backdrop blur pending |

## Remaining command and panel audit

- [ ] File: close all/others, reopen, rename, encoding, line endings, templates,
  page setup, print preview and browser preview targets.
- [ ] Edit: cut/copy/paste variants, duplicate, comment/uncomment, indentation,
  selection expansion, keyboard shortcut customization and preferences tabs.
- [ ] View: toolbars, status bar, split orientation, page/site views, responsive
  sizes, formatting marks, tag outlines, grids, margins, rulers and guidelines.
- [ ] Insert: images/alt text, hyperlinks/targets, bookmarks, entities, breaks,
  horizontal rules, lists, semantic elements, tables, form fields, media,
  metadata, stylesheet references, snippets and include/template handling.
- [ ] Format/Modify/Table: element properties, fonts, lists, alignment, CSS rules,
  selectors/cascade, box model, layout, table cells, spans, borders and dimensions.
- [ ] Tools: HTML/CSS diagnostics, standards compatibility, accessibility reports,
  broken/orphan links, spelling, source formatting and site-wide reports.
- [ ] Site: definitions, relative path rewrites, dependencies, assets, import,
  publishing protocols, transfer progress/cancellation, sync conflicts and secrets.
- [ ] Panels: Toolbox, Folder List, Tag/CSS Properties, Apply/Manage Styles,
  DOM, assets, snippets, find/results, accessibility, hyperlinks, compatibility,
  layers, behaviors and dynamic-data panels; classify obsolete integrations.
- [ ] Window/Help: tab commands, restore layouts, docking/floating, focus order,
  offline reference, shortcut discovery, version and third-party licenses.

Every audited action needs a source/version reference, independent behavior
specification, implemented command and test or a documented exclusion. Avoid
copying proprietary assets, legacy runtime implementations or incompatible code.

## Cambridge IGCSE ICT 0417

Initial mapping to the [2026-2028 syllabus, section 21](https://www.cambridgeinternational.org/Images/697139-2026-2028-syllabus.pdf).
The original offline fixture and native workflow harness in
`scripts/verify-authoring.ps1` exercise a bounded authoring task. Full syllabus
coverage and examination suitability are not claimed.

- [x] Offline editing of standard HTML/CSS and local project files.
- [x] Preserve authored source, Unicode and relative link text on save.
- [ ] Head metadata, titles, external stylesheets and target handling fixtures.
- [ ] Headings, lists, div/classes and text formatting workflows.
- [ ] Table structure, spans, cell dimensions and styling tasks.
- [ ] Images, alt text, aspect ratio, audio/video and controls.
- [ ] Relative/absolute links, bookmarks and email links.
- [ ] CSS selectors, precedence, typography, colors, spacing and borders.
- [ ] Browser testing, corrections, evidence screenshots and print output.

Verified native checkpoint: metadata/title and external CSS rendering, image
intrinsic width, table row/column spans, video controls, heading text/color edits,
undo/redo and safe save, browser rasterization at 1x/2x, and dark/light evidence
captures. A native workflow also inserts/saves/undoes/redoes a configured 4×3
table with caption and row/column headers while preserving unrelated source.
The broad groups above remain unchecked until their complete task
coverage, including print output, is implemented.

These checks do not claim Cambridge approval or full examination suitability.

## Research references

- [Dreamweaver workspace and user-guide navigation](https://helpx.adobe.com/dreamweaver/desktop/dreamweaver-workspaces-and-views/dreamweaver-workflow-workspace.html)
- [Adobe Dreamweaver support](https://www.adobe.com/support/dreamweaver/)
- [Expression Web resources and feature tutorials](https://any-expression.com/expression-web/?lang=en-gb)
- [Expression Web panel inventory](https://any-expression.com/expression-web/tips/task-panes.htm)
- [Cambridge syllabus overview](https://www.cambridgeinternational.org/programmes-and-qualifications/cambridge-igcse-information-and-communication-technology-0417/)
