//! Native workspace command inventory.

pub const MENUS: &[(&str, &[&str])] = &[
    ("File", &["New", "Open", "Save", "Save As", "Exit"]),
    (
        "Edit",
        &["Undo", "Redo", "Cut", "Copy", "Paste", "Preferences"],
    ),
    ("View", &["Design", "Split", "Code", "Live"]),
    ("Insert", &["Image", "Hyperlink", "Table", "Form"]),
    ("Format", &["Paragraph", "Bold", "Italic", "Lists"]),
    ("Tools", &["Validate HTML", "Validate CSS"]),
    ("Table", &["Insert Table", "Merge Cells", "Split Cells"]),
    ("Site", &["New Site", "Manage Sites"]),
    ("Data View", &["Data Sources"]),
    ("Panels", &["Folder List", "Toolbox", "CSS Properties"]),
    ("Window", &["New Window", "Reset Workspace"]),
    ("Help", &["Documentation", "About Websmith"]),
];
