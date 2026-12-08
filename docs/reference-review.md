# Reference implementation review

References are cloned separately under `.references/`, excluded from Git and
from all Cargo workspaces. Webryft does not depend on these local checkouts.
The Rune dependency and every Cargo patch remain pinned to
`c3a8473772204814c96a0ed9a42609b9a5828e39`.

| Reference | Material inspected | Webryft decision |
| --- | --- | --- |
| [Rune](https://github.com/anomalyco/rune) | ARCHITECTURE.md; rune README; Rune Kit code editor, menus, split panes, file tree; motion tokens; headless tooling | Retained native rendering, keyed analytic springs, Rune Kit source editor and menubar; native queued dialogs; background I/O; virtual file rows. Current Rune frame handling is single-threaded, so blocking filesystem work stays outside it. |
| [PhotoCraft](https://github.com/storytold/photocraft) | AGENTS.md; ui-egui/theme.rs; command separation | Independently authored semantic palette and separate application commands. Reference-repository contribution rules are not imported as Webryft policy. |
| [PdfCraft](https://github.com/storytold/pdfcraft) | ui-egui/home.rs | Compact welcome actions, clear recent-document hierarchy; original wording and layout. |
| [Craft Libraries](https://github.com/storytold/craft-libs) | docs/ui-docking.md; split/tab component inventory | Keep layout state in the application, separate from controls. Rune split panes are integrated; full transactional drag docking remains pending. The supplied ui-components-audit.md path is absent from the cloned current tree. |
| [Zed](https://github.com/zed-industries/zed) | UI/theme/workspace boundaries and GPUI animation example | Study semantic tokens and interruption-friendly motion. Independently implement in Rune; do not import GPL application source or GPUI as a dependency. |
| [Lapce](https://github.com/lapce/lapce) | README; lapce-app document model | Separate documents from views and background language services. LSP remains pending; Rune's editor is used instead of importing another editor. |
| [Project Phoenix](https://github.com/RoxasYTB/project-phoenix) | README, licensing, native layout reference | Independent client explicitly uses GPUI. No claim is made about the official Discord client's use of Rune. No Discord assets or branding are used. |
| [WebView2 samples](https://github.com/MicrosoftEdge/WebView2Samples) | Win32 host integration reference and Microsoft Learn | Asynchronous STA controller, child canvas, request deferrals and exact-origin messages. WebView2 renders authored websites only. |
| [webview2-rs](https://github.com/wravery/webview2-rs) | MIT binding callbacks, controller and environment examples | Independently implemented a safe host around webview2-com 0.39.1; no production nested message pump. |
| [html5gum](https://github.com/untitaker/html5gum) | MIT tokenizer, span emitter and raw-text state switching | Byte-ranged HTML edits; no document reserialization or copied parser implementation. |
| [Devicon](https://github.com/devicons/devicon), [Lucide](https://github.com/lucide-icons/lucide) | Local vector catalogues and licenses | Embed local SVG geometry at build time. Preserve license notices next to vendored assets. |

The linked [video](https://www.youtube.com/watch?v=zgdPbgWaobQ) could be opened
as a page, but the available tool did not expose playable frames. No visual
inspection of that video's animation is claimed. The hosted Rune component
gallery was inaccessible; the local framework examples and component source
were used instead.

No incompatible reference implementation is copied into Webryft. Vendored
assets and framework dependencies retain their own licenses. A complete
dependency license inventory is a remaining release gate.

## Local reference revisions

| Repository | Revision |
| --- | --- |
| Rune | c3a8473772204814c96a0ed9a42609b9a5828e39 |
| PhotoCraft | ea5d7155e80d096323af6fa463e86de1000f19b1 |
| PdfCraft | 5e5e85530eb436d0bc2db3eee12efd79de729f96 |
| Craft Libraries | 11151926ea81940b1cd16c2994b8f9b401f07be5 |
| Zed | 344bcda06a42124147911e689684d48a8853ef6b |
| Lapce | fbd06b35ba353d19e09a211509d902a2eb3ca294 |
| Project Phoenix | c4b51092db43628fef4fc98840a0721ed0723ace |
| Devicon | 32fe1d3b3f36ad11f90ab94f7db59738139c2bf6 |
| Lucide | 2f44fd7ca3943a86f73de4416ab316c8261eb232 |
| WebView2Samples | ded5c257ebcc650c74d753292b7790ee55428898 |
