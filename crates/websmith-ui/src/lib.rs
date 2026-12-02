//! Native workspace command inventory.

pub const MENUS: &[(&str, &[&str])] = &[
    ("File", &["New", "Open", "Save", "Save As", "Exit"]),
    (
        "Edit",
        &["Undo", "Redo", "Cut", "Copy", "Paste", "Preferences"],
    ),
    ("View", &["Code", "Split", "Design", "Live"]),
    ("Insert", &["Image", "Hyperlink", "Table", "Form"]),
    ("Modify", &["Properties", "Page Properties"]),
    ("Format", &["Paragraph", "Bold", "Italic", "Lists"]),
    ("Find", &["Find", "Replace"]),
    ("Tools", &["Validate HTML", "Validate CSS"]),
    ("Site", &["New Site", "Manage Sites"]),
    ("Window", &["Files", "Properties", "CSS Designer", "DOM"]),
    ("Help", &["Documentation", "About Websmith"]),
];
