# Architecture

Rune and Rune Kit own the native desktop interface. The original Iced frontend
remains independently buildable during migration. WebView2 is a Windows child
canvas for authored websites; it does not render application controls.

The Rune document owns a `TextEdit` and its undo history, the last-read bytes,
the clean editor snapshot and a stable ID. Both source input and visual edits
modify that same history. `websmith-html` tokenizes source with byte spans and
produces bounded patches; it never saves a serialized browser DOM.
`websmith-css` preserves unrelated declarations when updating an element style.
Shared core code owns atomic saving, conflict checks and local project I/O.

`preview` owns the current HTML target, view mode, source revision, selection,
computed values and debounced synchronization. A CSS source tab can keep the
HTML target visible. A visual operation activates the HTML tab it actually
edits, so Save and Undo act on the affected document.

`websmith-renderer` exposes a safe, thread-bound host. Its private Windows
module contains the COM/Win32 calls required by WebView2. All other modules,
including the Rune application, prohibit unsafe code. The host validates the
parent's process/thread, creates the environment/controller asynchronously,
and closes synchronously in Rune's window-release hook before HWND destruction.
COM references remain on the UI STA; filesystem requests use a sleeping worker
and WebView2 request deferrals. URL-decoded paths are canonicalized and checked
against the selected project; escaping paths and alternate streams are refused.

Unsaved HTML and open stylesheet buffers are served from memory under a local
HTTPS preview origin. Other project resources use the asynchronous file handler.
Virtual-folder mapping is deliberately not combined with request interception:
Microsoft documents that mapped requests bypass `WebResourceRequested`.

Design/Split responses block website scripts through CSP, while a host-injected
bridge handles element selection and plain-text edits. Live runs authored scripts
and accepts no visual mutation messages. Native messages must match the exact
document URL/revision; Rust also checks the current document ID and source bytes.
The bridge has no filesystem, terminal or general application-command API.

Browser physical bounds and rasterization scale follow Rune's drawn layout and
display scale. A browser capture backs the Rune canvas while menus/dialogs hide
the native child, avoiding HWND airspace covering native overlays. Captures happen
on content/selection changes, with no continuous screenshot loop.
Rendering and typing performance still require documented measurements.

Cross-platform document rendering, transactional drag docking and language
services remain later migration gates; no browser application shell is used.
