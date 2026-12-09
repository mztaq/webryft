//! Canvas actions and the shared Insert catalogue. All changes enter source undo history.
use crate::{preview::Mode, state::State};
use rune::{FileDialogOptions, Tx};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolPanel {
    Insert,
    Properties,
}

#[derive(Clone, Copy)]
pub struct InsertItem {
    pub key: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub icon: &'static rune::Icon,
    pub markup: &'static str,
}

use crate::icons;
pub const INSERTS: &[InsertItem] = &[
    InsertItem {
        key: "heading",
        name: "Heading",
        group: "Text",
        icon: &icons::HEADING,
        markup: "<h2>Heading</h2>",
    },
    InsertItem {
        key: "paragraph",
        name: "Paragraph",
        group: "Text",
        icon: &icons::TEXT,
        markup: "<p>Paragraph</p>",
    },
    InsertItem {
        key: "link",
        name: "Hyperlink",
        group: "Text",
        icon: &icons::LINK,
        markup: "<a href=\"page.html\">Link</a>",
    },
    InsertItem {
        key: "email",
        name: "Email link",
        group: "Text",
        icon: &icons::MAIL,
        markup: "<a href=\"mailto:name@example.com\">Email</a>",
    },
    InsertItem {
        key: "unordered",
        name: "Unordered list",
        group: "Text",
        icon: &icons::LIST,
        markup: "<ul>\n    <li>List item</li>\n</ul>",
    },
    InsertItem {
        key: "ordered",
        name: "Ordered list",
        group: "Text",
        icon: &icons::LIST_ORDERED,
        markup: "<ol>\n    <li>List item</li>\n</ol>",
    },
    InsertItem {
        key: "image",
        name: "Image…",
        group: "Media",
        icon: &icons::IMAGE,
        markup: "",
    },
    InsertItem {
        key: "video",
        name: "Video…",
        group: "Media",
        icon: &icons::VIDEO,
        markup: "",
    },
    InsertItem {
        key: "audio",
        name: "Audio…",
        group: "Media",
        icon: &icons::AUDIO,
        markup: "",
    },
    InsertItem {
        key: "table",
        name: "Table",
        group: "Structure",
        icon: &icons::TABLE,
        markup: "<table>\n    <caption>Table title</caption>\n    <tr><th scope=\"col\">Heading</th><th scope=\"col\">Heading</th></tr>\n    <tr><td>Cell</td><td>Cell</td></tr>\n</table>",
    },
    InsertItem {
        key: "div",
        name: "Division",
        group: "Structure",
        icon: &icons::LAYOUT,
        markup: "<div>\n    <p>Content</p>\n</div>",
    },
    InsertItem {
        key: "section",
        name: "Section",
        group: "Structure",
        icon: &icons::LAYOUT,
        markup: "<section>\n    <h2>Section heading</h2>\n    <p>Content</p>\n</section>",
    },
    InsertItem {
        key: "rule",
        name: "Horizontal rule",
        group: "Structure",
        icon: &icons::MINUS,
        markup: "<hr>",
    },
    InsertItem {
        key: "break",
        name: "Line break",
        group: "Structure",
        icon: &icons::CORNER,
        markup: "<br>",
    },
    InsertItem {
        key: "form",
        name: "Form",
        group: "Forms",
        icon: &icons::FORM,
        markup: "<form method=\"get\">\n    <label>Name <input name=\"name\" type=\"text\"></label>\n    <button type=\"submit\">Submit</button>\n</form>",
    },
    InsertItem {
        key: "input",
        name: "Text field",
        group: "Forms",
        icon: &icons::FORM,
        markup: "<label>Label <input name=\"field\" type=\"text\"></label>",
    },
    InsertItem {
        key: "button",
        name: "Button",
        group: "Forms",
        icon: &icons::RECTANGLE,
        markup: "<button type=\"button\">Button</button>",
    },
];

impl State {
    pub fn insert_item(&mut self, key: &str, tx: &mut Tx) {
        self.context = None;
        self.menu = None;
        let Some(item) = INSERTS.iter().find(|item| item.key == key) else {
            return;
        };
        if self.home
            || self
                .docs
                .get(self.active)
                .is_none_or(|d| d.language() != "HTML")
            || self.preview.mode == Mode::Live
        {
            self.notice(
                "Open an HTML file in Code, Design or Split to insert elements",
                true,
            );
            return;
        }
        if matches!(key, "image" | "video" | "audio") {
            let kind = item.key;
            // Fence the asynchronous picker to this document and source revision.
            let Some(doc) = self.docs.get(self.active) else {
                return;
            };
            let id = doc.id;
            let source = doc.edit.text.clone();
            let selection = self.preview.selected;
            tx.open_file(
                FileDialogOptions {
                    title: format!("Insert {kind}"),
                    ..Default::default()
                },
                move |s: &mut State, result, tx| {
                    let path = match result {
                        Ok(Some(path)) => path,
                        Ok(None) => return,
                        Err(e) => {
                            s.notice(e.to_string(), true);
                            return;
                        }
                    };
                    if s.docs
                        .get(s.active)
                        .is_none_or(|d| d.id != id || d.edit.text != source)
                        || s.preview.selected != selection
                    {
                        s.notice(
                            "Document or selection changed while choosing media; insert again",
                            true,
                        );
                        return;
                    }
                    let Some(base) = s.docs[s.active].path.as_ref().and_then(|p| p.parent()) else {
                        s.notice("Save this HTML file before inserting local media", true);
                        return;
                    };
                    let (Ok(base), Ok(path)) = (base.canonicalize(), path.canonicalize()) else {
                        s.notice("The document folder or media file is unavailable", true);
                        return;
                    };
                    let Ok(relative) = path.strip_prefix(&base) else {
                        s.notice(
                            "Choose media inside this document's folder or a subfolder",
                            true,
                        );
                        return;
                    };
                    let src = relative
                        .components()
                        .map(|part| {
                            part.as_os_str()
                                .to_string_lossy()
                                .bytes()
                                .map(|b| {
                                    if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                                        (b as char).to_string()
                                    } else {
                                        format!("%{b:02X}")
                                    }
                                })
                                .collect::<String>()
                        })
                        .collect::<Vec<_>>()
                        .join("/");
                    let markup = match kind {
                        "image" => format!("<img src=\"{src}\" alt=\"\">"),
                        "video" => format!("<video src=\"{src}\" controls></video>"),
                        _ => format!("<audio src=\"{src}\" controls></audio>"),
                    };
                    s.insert_markup(&markup, tx);
                },
            );
        } else {
            self.insert_markup(item.markup, tx);
        }
    }
    pub fn insert_markup(&mut self, markup: &str, tx: &mut Tx) {
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        if doc.language() != "HTML" || self.preview.mode == Mode::Live {
            self.notice(
                "Open an HTML file in Code, Design or Split to insert elements",
                true,
            );
            return;
        }
        if self.preview.mode == Mode::Code {
            doc.edit.undo_group(|edit| edit.insert(markup));
            self.source_changed(tx);
        } else {
            let patch = self
                .preview
                .model
                .as_ref()
                .ok_or_else(|| "Preview is not ready".to_owned())
                .and_then(|model| model.insert_after(self.preview.selected, markup));
            self.apply_visual_patch(patch, tx);
            self.preview.selected = None;
        }
    }
    pub fn edit_canvas_text(&mut self) {
        self.context = None;
        self.preview_visibility();
        if let (Some(host), Some(id)) = (&self.preview.host, self.preview.selected) {
            let _ = host.edit_text(id, self.preview.revision());
        }
    }
    pub fn canvas_source(&mut self, tx: &mut Tx) {
        self.context = None;
        self.preview.mode = Mode::Code;
        if let Some(i) = self.preview_index() {
            self.active = i;
            tx.focus(format!("source-{}", self.docs[i].id), false);
        }
    }
    pub fn canvas_structure(&mut self, duplicate: bool, tx: &mut Tx) {
        self.context = None;
        let patch = self
            .preview
            .model
            .as_ref()
            .ok_or_else(|| "Preview is not ready".to_owned())
            .and_then(|model| {
                let id = self.preview.selected.ok_or("Select an element")?;
                if duplicate {
                    model.duplicate(id)
                } else {
                    model.remove(id)
                }
            });
        self.apply_visual_patch(patch, tx);
        self.preview.selected = None;
    }
    pub fn canvas_parent(&mut self) {
        self.context = None;
        if let Some(parent) = self
            .preview
            .model
            .as_ref()
            .and_then(|m| m.elements.get(self.preview.selected?))
            .and_then(|n| n.parent)
        {
            self.select_element(parent);
        }
    }
}
