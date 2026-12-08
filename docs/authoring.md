# Native website authoring

Open an HTML file or project and choose Code, Design, Split or Live above the
document. Code uses Rune's editor. Design selects actual HTML elements and
supports double-click editing of simple text. Split keeps source and the website
visible together; unsaved source changes synchronize after 250 ms of quiet.
Live enables authored scripts and normal website interaction. Relative pages open
within the project; user-initiated external links use the system handler.

The inspector shows the browser's DOM, including implied nodes, in virtualized
rows. Find an element by tag or ID, select it and edit text, an attribute or an
element CSS declaration. Browser selection also selects its opening source tag.
Computed values are read from WebView2. Attribute and CSS fields apply explicitly;
each operation is one source undo transaction. Save uses the existing conflict-
aware atomic writer. Preview IDs and editing decorations are never saved.

Open a linked CSS file to edit its source in Split while retaining the last HTML
canvas. Open stylesheet buffers override disk bytes in the preview. Visual element
styles currently edit standard inline CSS in the HTML; the application activates
that HTML tab when applying such an operation. Selector/rule designer commands
for editing an external stylesheet are not yet implemented. Refresh reloads disk
assets after changes made outside Webryft.

Use the Properties panel's scroll area to reach all controls in compact windows.
The explorer yields space to the inspector below 1100 points. Both retain the
existing theme and spring tokens; reduced motion follows the user's preference.

## Source-preservation limits

- Plain-text edits require an unambiguous leaf element. Nested markup, comments,
  raw script/style text and ambiguous unclosed elements require Code view.
- Visual attributes use a supported standard-attribute list. Duplicate attributes
  are rejected. CSS fallbacks with duplicate declarations require source editing.
- Browser DOM inspection currently reports the first 2000 elements. Dynamic Live
  DOM inspection and visual editing of script-generated nodes are pending.
- UTF-8 source documents retain the existing 16 MiB limit. Local preview assets
  are limited to 128 MiB each, with at most 64 simultaneous deferred requests.
- The website is reloaded after source edits; form state and scroll are not a
  persistent browser session. There is no page-serialization fallback.
- Full CSS selector editing, table structure commands, publishing, LSP, terminal,
  Git and full Dreamweaver/Expression Web parity remain open.

## Reproducible verification

`scripts/verify-rune.ps1` runs all Rune checks and invokes
`scripts/verify-authoring.ps1`. The latter runs real WebView2 tests, captures
actual desktop windows, then replays Rune UI input to edit heading text/color,
save, undo/redo and switch through all views. It compares the resulting HTML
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

Native windows normally run on the caller's desktop. The optional private Win32
desktop path uses the same
executable, native WebView2 controller, Rune input replay and source assertions;
it never switches the user's input desktop. Reproduce that path locally with
`scripts/verify-authoring.ps1 -IsolatedDesktop`. Ordinary local verification opens
visible windows. Replay must report completion as well as match the saved bytes.
The private-desktop child runs without elevation, avoiding
[WebView2's elevated custom-desktop broker dependency](https://github.com/MicrosoftEdge/WebView2Feedback/issues/2005).
Local isolated runs apply Windows' normal-user token policy. Opt-in isolated CI creates a
temporary standard account because its UAC-disabled administrator tokens retain
an elevation flag even after filtering. It verifies non-elevation, grants that
account access to test files and the window station, then restores access grants
and removes the account. Passwords stay in memory and are never command arguments.
The account also receives temporary access to the session object namespace and
Chromium's shared startup mutex at medium integrity. The harness verifies those
permissions while impersonating the account, then restores the original access
rules and mutex integrity label after each window. Failed captures retain
browser startup logs with the visual artifacts; profile directories stay excluded.
The scripted case explicitly selects GPU startup (`RUNE_CPU_FIRST=off`) because
the pinned Rune revision starts native replay's clock on GPU acquisition. Its
adaptive policy otherwise stays on the CPU on software-only runners. The four
non-scripted captures keep the default policy; ordinary application startup is
unchanged and the harness restores the environment after each case.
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
