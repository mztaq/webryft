//! One command catalogue for menus and the command palette.
use crate::preview::Mode;
use crate::state::{CloseIntent, State};
use rune::Tx;

#[derive(Clone, Copy)]
pub enum Action {
    Site,
    Html,
    Css,
    Open,
    Project,
    Save,
    SaveAs,
    Close,
    Undo,
    Redo,
    Home,
    Formats,
    Insert,
    Format,
    View(Mode),
    Files,
    Properties,
    Wrap,
    Theme,
    Motion,
    Settings,
}

pub struct Command {
    pub id: &'static str,
    pub title: &'static str,
    pub menu: &'static str,
    pub shortcut: &'static str,
    pub action: Action,
}

pub const COMMANDS: &[Command] = &[
    Command {
        id: "settings",
        title: "Settings…",
        menu: "Preferences",
        shortcut: "Ctrl+,",
        action: Action::Settings,
    },
    Command {
        id: "view-code",
        title: "Code view",
        menu: "View",
        shortcut: "",
        action: Action::View(Mode::Code),
    },
    Command {
        id: "view-design",
        title: "Design view",
        menu: "View",
        shortcut: "",
        action: Action::View(Mode::Design),
    },
    Command {
        id: "view-split",
        title: "Split view",
        menu: "View",
        shortcut: "",
        action: Action::View(Mode::Split),
    },
    Command {
        id: "view-live",
        title: "Live view",
        menu: "View",
        shortcut: "",
        action: Action::View(Mode::Live),
    },
    Command {
        id: "new-project",
        title: "New website…",
        menu: "File",
        shortcut: "",
        action: Action::Site,
    },
    Command {
        id: "new-html",
        title: "New HTML file",
        menu: "File",
        shortcut: "Ctrl+N",
        action: Action::Html,
    },
    Command {
        id: "new-css",
        title: "New stylesheet",
        menu: "File",
        shortcut: "",
        action: Action::Css,
    },
    Command {
        id: "open",
        title: "Open file…",
        menu: "File",
        shortcut: "Ctrl+O",
        action: Action::Open,
    },
    Command {
        id: "project",
        title: "Open project…",
        menu: "File",
        shortcut: "Ctrl+Shift+O",
        action: Action::Project,
    },
    Command {
        id: "save",
        title: "Save",
        menu: "File",
        shortcut: "Ctrl+S",
        action: Action::Save,
    },
    Command {
        id: "save-as",
        title: "Save As…",
        menu: "File",
        shortcut: "Ctrl+Shift+S",
        action: Action::SaveAs,
    },
    Command {
        id: "close",
        title: "Close document",
        menu: "File",
        shortcut: "Ctrl+W",
        action: Action::Close,
    },
    Command {
        id: "undo",
        title: "Undo",
        menu: "Edit",
        shortcut: "Ctrl+Z",
        action: Action::Undo,
    },
    Command {
        id: "redo",
        title: "Redo",
        menu: "Edit",
        shortcut: "Ctrl+Shift+Z",
        action: Action::Redo,
    },
    Command {
        id: "home",
        title: "Home",
        menu: "File",
        shortcut: "",
        action: Action::Home,
    },
    Command {
        id: "formats",
        title: "New file…",
        menu: "File",
        shortcut: "",
        action: Action::Formats,
    },
    Command {
        id: "format-code",
        title: "Format code",
        menu: "Edit",
        shortcut: "Alt+Shift+F",
        action: Action::Format,
    },
    Command {
        id: "insert-panel",
        title: "Insert",
        menu: "View",
        shortcut: "",
        action: Action::Insert,
    },
    Command {
        id: "files",
        title: "Toggle file explorer",
        menu: "View",
        shortcut: "Ctrl+B",
        action: Action::Files,
    },
    Command {
        id: "properties",
        title: "Element properties",
        menu: "View",
        shortcut: "",
        action: Action::Properties,
    },
    Command {
        id: "wrap",
        title: "Toggle word wrap",
        menu: "View",
        shortcut: "",
        action: Action::Wrap,
    },
    Command {
        id: "theme",
        title: "Switch light / dark theme",
        menu: "Preferences",
        shortcut: "",
        action: Action::Theme,
    },
    Command {
        id: "motion",
        title: "Toggle reduced motion",
        menu: "Preferences",
        shortcut: "",
        action: Action::Motion,
    },
];

pub fn execute(s: &mut State, action: Action, tx: &mut Tx) {
    s.palette = false;
    s.menu = None;
    s.context = None;
    match action {
        Action::Site => s.new_project(tx),
        Action::Html => s.create(0),
        Action::Css => s.create(1),
        Action::Open => s.open_file(tx),
        Action::Project => s.open_project(tx),
        Action::Save => s.save(false, tx),
        Action::SaveAs => s.save(true, tx),
        Action::Close => {
            if let Some(d) = s.docs.get(s.active) {
                s.request_close(CloseIntent::Tab(d.id));
            }
        }
        Action::Undo => {
            if let Some(d) = s.docs.get_mut(s.active) {
                d.edit.undo();
            }
        }
        Action::Redo => {
            if let Some(d) = s.docs.get_mut(s.active) {
                d.edit.redo();
            }
        }
        Action::Home => s.home = true,
        Action::Formats => {
            s.home = true;
            s.all = true;
            tx.focus("format-search", false);
        }
        Action::Insert => {
            s.tools = crate::authoring::ToolPanel::Insert;
            s.right = true;
        }
        Action::Format => s.format_code(tx),
        Action::View(mode) => {
            if mode == Mode::Code || s.preview_index().is_some() {
                s.preview.mode = mode;
            } else {
                s.notice("Open an HTML document to preview a website", true);
            }
        }
        Action::Files => s.left = !s.left,
        Action::Properties => {
            s.tools = crate::authoring::ToolPanel::Properties;
            s.right = true;
        }
        Action::Wrap => s.wrap = !s.wrap,
        Action::Theme => {
            s.session.light = !s.session.light;
            s.persist_preferences();
        }
        Action::Motion => {
            s.session.reduced_motion = !s.session.reduced_motion;
            s.persist_preferences();
        }
        Action::Settings => s.settings = true,
    }
    if matches!(action, Action::Undo | Action::Redo) {
        s.source_changed(tx);
    } else {
        s.checkpoint_active();
    }
    s.sync_presence();
}
