//! Native views. State and commands own application behaviour.
use crate::{
    commands::{self, Action, COMMANDS},
    icons,
    preview::Mode,
    state::{CloseIntent, State, filename},
    theme::{self, Theme},
};
use rune::{Cx, El, Icon, ScrollSpec, TextStyle, Transition, col, el, icon, row, text};
use rune_kit::{CodeEditor, Dialog, Menu, MenuItem, Menubar, MenubarMenu, SplitAxis, SplitPane};
use websmith_ui::formats::{self, FORMATS};

fn label(value: impl Into<String>, t: Theme) -> El {
    text(value).font(theme::BODY).color(t.text)
}
fn muted(value: impl Into<String>, t: Theme) -> El {
    text(value).font(theme::LABEL).color(t.muted)
}
fn title(value: impl Into<String>, t: Theme) -> El {
    text(value).font(theme::TITLE).color(t.text)
}
fn space() -> El {
    el().grow(1.0).min_w(0.0)
}
fn rule(t: Theme) -> El {
    el().w_full().h(1.0).fill(t.border)
}

fn control(key: impl Into<String>, name: &str, mark: &'static Icon, active: bool, t: Theme) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .focusable(true)
        .h(theme::CONTROL)
        .px(9.0)
        .gap(theme::GAP)
        .center_y()
        .radius(theme::RADIUS)
        .fill(if active { t.selected } else { t.panel })
        .hover_fill(t.hover)
        .press_scale(0.98)
        .motion(theme::MOTION)
        .child(icon(mark, 16.0).color(if active { t.accent } else { t.muted }))
        .child(label(name, t))
}

fn icon_button(
    key: impl Into<String>,
    name: &str,
    mark: &'static Icon,
    active: bool,
    t: Theme,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.to_owned())
        .help(name.to_owned())
        .focusable(true)
        .size(30.0, 30.0)
        .center()
        .radius(theme::RADIUS)
        .fill(if active { t.selected } else { t.panel })
        .hover_fill(t.hover)
        .press_scale(0.94)
        .motion(theme::MOTION)
        .child(icon(mark, 17.0).color(t.muted))
}

fn topbar(s: &State, t: Theme, width: f32, layers: &mut Vec<El>) -> El {
    let mut bar = row()
        .key("app-toolbar")
        .w_full()
        .h(44.0)
        .px(14.0)
        .gap(5.0)
        .center_y()
        .fill(t.panel)
        .child(icon(&icons::BRAND, 23.0).color(t.accent))
        .child(
            text("Webryft")
                .font(TextStyle {
                    size: 14.0,
                    weight: 650.0,
                    ..theme::BODY
                })
                .color(t.text),
        )
        .child(el().w(20.0));
    let mut menus = Menubar::new("main-menu")
        .open(s.menu.as_deref())
        .on_open_change(|s: &mut State, key| s.menu = key.map(str::to_owned));
    for name in ["File", "Edit", "View", "Preferences"] {
        let mut menu = Menu::new(format!("menu-{name}"));
        for command in COMMANDS.iter().filter(|c| c.menu == name) {
            let action = command.action;
            menu = menu.item(
                MenuItem::new(command.title)
                    .key(format!("command-{}", command.id))
                    .shortcut(command.shortcut)
                    .on_select_tx(move |s: &mut State, tx| commands::execute(s, action, tx)),
            );
        }
        menus = menus.menu(MenubarMenu::new(name, menu));
    }
    bar = bar.child(menus.build(&t.kit(), layers));
    bar = bar.child(space());
    let search = if width > 1050.0 {
        control(
            "command-palette",
            "Search commands",
            &icons::SEARCH,
            false,
            t,
        )
        .child(muted("Ctrl+Shift+P", t))
    } else {
        icon_button(
            "command-palette",
            "Search commands",
            &icons::SEARCH,
            false,
            t,
        )
    };
    bar.child(search.on_press_tx(|s: &mut State, tx| {
        s.palette = true;
        s.palette_query = rune::TextEdit::new("");
        tx.focus("palette-input", false);
    }))
    .child(
        icon_button(
            "theme-toggle",
            "Switch theme",
            &icons::SUN,
            s.session.light,
            t,
        )
        .on_press_tx(|s: &mut State, tx| commands::execute(s, Action::Theme, tx)),
    )
}

fn sidebar(s: &State, t: Theme) -> El {
    let mut panel = col()
        .key("explorer")
        .h_full()
        .w_full()
        .min_w(0.0)
        .fill(t.panel)
        .padding(12.0)
        .gap(6.0)
        .child(
            control("welcome", "Welcome", &icons::HOME, s.home, t)
                .w_full()
                .on_press(|s: &mut State| s.home = true),
        )
        .child(
            control("open-file", "Open file", &icons::FILE, false, t)
                .w_full()
                .on_press_tx(State::open_file),
        )
        .child(
            control("open-project", "Open project", &icons::FOLDER, false, t)
                .w_full()
                .on_press_tx(State::open_project),
        )
        .child(el().h(18.0))
        .child(
            row()
                .w_full()
                .center_y()
                .child(muted("EXPLORER", t))
                .child(space())
                .child(
                    icon_button("refresh", "Refresh folder", &icons::REFRESH, false, t).on_press(
                        |s: &mut State| {
                            if let Some(path) = s.folder.clone() {
                                s.browse(path, false);
                            }
                        },
                    ),
                ),
        );
    let mut files = col().w_full().gap(2.0);
    if let Some(folder) = &s.folder {
        files = files.child(label(filename(folder), t));
        if let Some(parent) = folder
            .parent()
            .filter(|_| s.project_root.as_ref() != Some(folder))
        {
            let path = parent.to_owned();
            files = files.child(
                control("parent-folder", "Parent folder", &icons::UP, false, t)
                    .w_full()
                    .on_press(move |s: &mut State| s.browse(path.clone(), false)),
            );
        }
        files = files.child(
            col()
                .key("virtual-files")
                .w_full()
                .growth(Default::default())
                .virtual_rows(
                    s.entries.len(),
                    29.0,
                    |s: &State, i| format!("file-{}", s.entries[i].path.display()).into(),
                    move |s: &State, i| file_row(s, i, t),
                ),
        );
        if s.entries.is_empty() {
            files = files.child(muted("This folder is empty", t));
        }
    } else {
        files = files
            .child(muted("No project open", t))
            .child(el().h(4.0))
            .child(
                text("Open a folder to explore your files.")
                    .font(theme::LABEL)
                    .color(t.muted)
                    .wrap(),
            );
    }
    panel = panel.child(files.grow(1.0).min_h(0.0).scroll(ScrollSpec::default()));
    if !s.docs.is_empty() {
        panel = panel.child(rule(t)).child(muted("OPEN DOCUMENTS", t));
        for (i, d) in s.docs.iter().enumerate().take(6) {
            let (mark, _) = icons::for_filename(&d.name);
            panel = panel.child(
                control(
                    format!("open-doc-{}", d.id),
                    &d.name,
                    mark,
                    !s.home && s.active == i,
                    t,
                )
                .w_full()
                .on_press(move |s: &mut State| {
                    s.active = i;
                    s.home = false;
                }),
            );
        }
    }
    panel.child(rule(t)).child(
        row()
            .h(34.0)
            .gap(8.0)
            .center_y()
            .child(icon(&icons::BRAND, 17.0).color(t.muted))
            .child(muted("Free & open source", t)),
    )
}

fn file_row(s: &State, index: usize, t: Theme) -> El {
    let entry = &s.entries[index];
    let path = entry.path.clone();
    let directory = entry.directory;
    let name = filename(&path);
    let (mark, tint) = if directory {
        (&icons::FOLDER, t.muted)
    } else {
        icons::for_filename(&name)
    };
    row()
        .role("button")
        .label(name.clone())
        .help(path.display().to_string())
        .focusable(true)
        .w_full()
        .h(29.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .hover_fill(t.hover)
        .motion(theme::MOTION)
        .child(icon(mark, 16.0).color(tint))
        .child(label(name, t).min_w(0.0))
        .on_press(move |s: &mut State| {
            if directory {
                s.browse(path.clone(), false);
            } else {
                s.open(path.clone());
            }
        })
}

fn format_card(index: usize, t: Theme) -> El {
    let f = &FORMATS[index];
    let (mark, tint) = icons::format(f.extension, f.color);
    row()
        .key(format!("format-{index}"))
        .role("button")
        .label(format!("New {} file", f.name))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h(76.0)
        .padding(14.0)
        .gap(14.0)
        .center_y()
        .radius(8.0)
        .fill(t.raised)
        .border(1.0, t.border)
        .hover_fill(t.hover)
        .hover_border(t.accent)
        .press_scale(0.985)
        .motion(theme::MOTION)
        .child(icon(mark, 28.0).color(tint))
        .child(
            col()
                .gap(5.0)
                .min_w(0.0)
                .child(label(f.name, t))
                .child(muted(format!(".{}", f.extension), t)),
        )
        .on_press(move |s: &mut State| s.create(index))
}

fn welcome(s: &State, t: Theme, width: f32) -> El {
    let inset = if width > 1100.0 { 42.0 } else { 24.0 };
    let columns = if width >= 1150.0 { 3 } else { 2 };
    let mut page = col()
        .key("welcome-content")
        .w_full()
        .gap(22.0)
        .padding(inset)
        .child(
            row()
                .gap(10.0)
                .center_y()
                .child(icon(&icons::BRAND, 23.0).color(t.accent))
                .child(muted("YOUR WORKSPACE, REIMAGINED", t)),
        )
        .child(
            col()
                .gap(9.0)
                .child(
                    text("Make something for the web.")
                        .font(TextStyle {
                            size: if width > 1150.0 { 32.0 } else { 26.0 },
                            weight: 600.0,
                            ..theme::BODY
                        })
                        .color(t.text),
                )
                .child(label("Start with a file. Make it your own.", t)),
        )
        .child(
            row()
                .w_full()
                .gap(10.0)
                .child(
                    control("welcome-open-file", "Open file", &icons::FILE, true, t)
                        .h(36.0)
                        .on_press_tx(State::open_file),
                )
                .child(
                    control(
                        "welcome-open-project",
                        "Open project",
                        &icons::FOLDER,
                        false,
                        t,
                    )
                    .h(36.0)
                    .on_press_tx(State::open_project),
                ),
        )
        .child(rule(t));
    let search = row()
        .w(if width > 1000.0 { 240.0 } else { 180.0 })
        .h(32.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(theme::RADIUS)
        .fill(t.raised)
        .border(1.0, t.border)
        .child(icon(&icons::SEARCH, 15.0).color(t.muted))
        .child(
            rune::text_input(&s.query, theme::BODY)
                .key("format-search")
                .label("Search file formats")
                .placeholder("Search formats…", t.muted)
                .color(t.text)
                .caret(t.accent, t.selected)
                .on_edit(|s: &mut State| &mut s.query)
                .grow(1.0)
                .min_w(0.0),
        );
    page = page.child(
        row()
            .w_full()
            .center_y()
            .gap(12.0)
            .child(title("New file", t))
            .child(space())
            .child(search),
    );
    let indexes: Vec<_> = FORMATS
        .iter()
        .enumerate()
        .filter(|(i, f)| {
            if s.all || !s.query.text.trim().is_empty() {
                formats::matches(f, &s.query.text)
            } else {
                *i < formats::POPULAR
            }
        })
        .map(|(i, _)| i)
        .collect();
    let mut grid = col().w_full().gap(10.0);
    for chunk in indexes.chunks(columns) {
        let mut tiles = row().w_full().gap(10.0);
        for &i in chunk {
            tiles = tiles.child(format_card(i, t));
        }
        for _ in chunk.len()..columns {
            tiles = tiles.child(space());
        }
        grid = grid.child(tiles);
    }
    if indexes.is_empty() {
        grid = grid.child(muted(
            "No matching formats. Try a name, extension or category.",
            t,
        ));
    }
    page = page.child(grid).child(
        row()
            .w_full()
            .center_y()
            .child(muted(format!("{} formats available", FORMATS.len()), t))
            .child(space())
            .child(
                control(
                    "all-formats",
                    if s.all {
                        "Popular formats"
                    } else {
                        "Browse all formats"
                    },
                    &icons::ARROW,
                    s.all,
                    t,
                )
                .on_press(|s: &mut State| s.all = !s.all),
            ),
    );
    if !s.all && s.query.text.trim().is_empty() {
        page = page
            .child(rule(t))
            .child(title("Pick up where you left off", t));
        if s.session.recent_projects.is_empty() && s.session.recent_files.is_empty() {
            page = page.child(
                row()
                    .gap(12.0)
                    .center_y()
                    .child(icon(&icons::CLOCK, 22.0).color(t.muted))
                    .child(
                        col()
                            .gap(4.0)
                            .child(label("A fresh start", t))
                            .child(muted("Your recent files and projects will appear here.", t)),
                    ),
            );
        } else {
            let mut recent = col().w_full().gap(4.0);
            for path in s.session.recent_projects.iter().take(3) {
                let path = path.clone();
                recent = recent.child(
                    control(
                        format!("recent-project-{}", path.display()),
                        &filename(&path),
                        &icons::FOLDER,
                        false,
                        t,
                    )
                    .w_full()
                    .on_press(move |s: &mut State| s.browse(path.clone(), true)),
                );
            }
            for path in s.session.recent_files.iter().take(3) {
                let path = path.clone();
                recent = recent.child(
                    control(
                        format!("recent-file-{}", path.display()),
                        &filename(&path),
                        &icons::FILE,
                        false,
                        t,
                    )
                    .w_full()
                    .on_press(move |s: &mut State| s.open(path.clone())),
                );
            }
            page = page.child(recent);
        }
    }
    page.scroll(ScrollSpec::default())
}

fn editor(s: &State, t: Theme, height: f32) -> El {
    let doc = &s.docs[s.active];
    let syntax = formats::for_filename(&doc.name).map_or("text", |f| f.syntax);
    let mut tabs = row()
        .key("document-tabs")
        .role("tablist")
        .label("Documents")
        .w_full()
        .h(40.0)
        .gap(1.0)
        .fill(t.panel);
    for (i, d) in s.docs.iter().enumerate() {
        let id = d.id;
        let (mark, tint) = icons::for_filename(&d.name);
        tabs = tabs.child(
            row()
                .key(format!("tab-{id}"))
                .role("tab")
                .checked(i == s.active)
                .label(d.name.clone())
                .focusable(true)
                .h(40.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .fill(if i == s.active { t.canvas } else { t.panel })
                .hover_fill(t.hover)
                .motion(theme::MOTION)
                .child(icon(mark, 15.0).color(tint))
                .child(label(&d.name, t))
                .child(muted(
                    if d.saving {
                        "…"
                    } else if d.dirty() {
                        "•"
                    } else {
                        ""
                    },
                    t,
                ))
                .child(
                    icon_button(
                        format!("close-{id}"),
                        &format!("Close {}", d.name),
                        &icons::CLOSE,
                        false,
                        t,
                    )
                    .size(20.0, 22.0)
                    .on_press(move |s: &mut State| s.request_close(CloseIntent::Tab(id))),
                )
                .on_press(move |s: &mut State| {
                    s.active = i;
                    s.home = false;
                }),
        );
    }
    tabs = tabs.child(
        icon_button("new-tab", "New HTML file", &icons::PLUS, false, t)
            .on_press(|s: &mut State| s.create(0)),
    );
    let source = CodeEditor::new(&doc.edit)
        .style(TextStyle {
            size: 14.0,
            ..t.kit().ty.mono
        })
        .label(format!("{} source", doc.name))
        .language(syntax)
        .height((height - 150.0).max(180.0))
        .plain()
        .scroll_bar(true)
        .wrap(s.wrap)
        .auto_close_pairs(true)
        .on_edit(|s: &mut State| &mut s.docs[s.active].edit)
        .on_change(|s: &mut State, tx| s.source_changed(tx))
        .build(&t.kit())
        .key(format!("source-{}", doc.id))
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0);
    let canvas_content = if let Some(image) = &s.preview.snapshot {
        el().w_full().h_full().pixels(image.pixels())
    } else {
        col()
            .grow(1.0)
            .w_full()
            .center()
            .gap(10.0)
            .child(icon(&icons::CODE, 28.0).color(t.muted))
            .child(label("Website canvas", t))
            .child(muted(&s.preview.message, t))
    };
    let canvas = col()
        .key("website-canvas")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.canvas)
        .child(canvas_content)
        .on_drawn_layout_tx(|s: &mut State, rect, tx| {
            s.preview_layout(rect, f64::from(tx.scale()));
            tx.live_only();
        });
    let body = if s.preview_index().is_none() || s.preview.mode == Mode::Code {
        source
    } else if s.preview.mode == Mode::Split {
        SplitPane::new(SplitAxis::Horizontal, s.preview.split, source, canvas)
            .key("source-preview")
            .on_change(|s: &mut State, ratio| s.preview.split = ratio)
            .build(&t.kit())
    } else {
        canvas
    };
    let mut modes = row().gap(2.0).center_y();
    if s.preview_index().is_some() {
        for mode in Mode::ALL {
            let mark = match mode {
                Mode::Code => &icons::CODE,
                Mode::Design => &icons::DESIGN,
                Mode::Split => &icons::SPLIT,
                Mode::Live => &icons::LIVE,
            };
            modes = modes.child(
                control(
                    format!("mode-{}", mode.name()),
                    mode.name(),
                    mark,
                    s.preview.mode == mode,
                    t,
                )
                .on_press_tx(move |s: &mut State, tx| commands::execute(s, Action::View(mode), tx)),
            );
        }
    } else {
        modes = modes.child(muted("Code", t));
    }
    col()
        .key("editor")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.canvas)
        .child(el().w_full().h(40.0).child(tabs).scroll_x())
        .child(rule(t))
        .child(
            row()
                .w_full()
                .h(34.0)
                .px(14.0)
                .gap(8.0)
                .center_y()
                .child(modes)
                .child(space())
                .child(
                    icon_button(
                        "refresh-preview",
                        "Refresh website",
                        &icons::REFRESH,
                        false,
                        t,
                    )
                    .on_press_tx(|s: &mut State, tx| s.refresh_preview(tx)),
                )
                .child(
                    icon_button("save-document", "Save document", &icons::SAVE, false, t)
                        .on_press_tx(|s: &mut State, tx| s.save(false, tx)),
                ),
        )
        .child(body.grow(1.0).min_h(0.0).min_w(0.0))
}

fn authoring_field(
    s: &State,
    key: &str,
    title: &str,
    edit: fn(&mut State) -> &mut rune::TextEdit,
    value: &rune::TextEdit,
    t: Theme,
) -> El {
    let _ = s;
    col().w_full().gap(5.0).child(muted(title, t)).child(
        rune::text_input(value, theme::BODY)
            .key(key.to_owned())
            .label(title.to_owned())
            .color(t.text)
            .caret(t.accent, t.selected)
            .on_edit(edit)
            .w_full()
            .h(30.0)
            .px(8.0)
            .fill(t.canvas)
            .border(1.0, t.border)
            .radius(theme::RADIUS),
    )
}

fn dom_key(s: &State, index: usize) -> String {
    s.preview.dom[index]
        .source
        .map_or_else(|| format!("dom-implied-{index}"), |id| format!("dom-{id}"))
}
fn dom_row(s: &State, index: usize, t: Theme) -> El {
    let node = &s.preview.dom[index];
    let source = node.source;
    let selected = source.is_some() && source == s.preview.selected;
    row()
        .role("treeitem")
        .label(format!("Select {}", node.name))
        .focusable(source.is_some())
        .w_full()
        .h(26.0)
        .pl(6.0 + (node.depth as f32 * 9.0).min(48.0))
        .radius(3.0)
        .fill(if selected { t.selected } else { t.panel })
        .hover_fill(t.hover)
        .motion(theme::MOTION)
        .child(
            text(&node.name)
                .font(theme::LABEL)
                .color(if selected { t.accent } else { t.muted }),
        )
        .on_press(move |s: &mut State| {
            if let Some(id) = source {
                s.select_element(id);
            }
        })
}

fn authoring_properties(s: &State, t: Theme) -> El {
    let p = &s.preview;
    let mut panel = col()
        .key("properties")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(10.0)
        .fill(t.panel)
        .child(muted("DOM INSPECTOR", t));
    if p.mode == Mode::Live {
        return panel
            .child(label("Live website", t))
            .child(muted("Switch to Design or Split to edit elements.", t));
    }
    if let Some(model) = &p.model {
        panel = panel.child(
            rune::text_input(&p.dom_query, theme::BODY)
                .key("dom-search")
                .label("Find an element")
                .placeholder("Find element", t.muted)
                .color(t.text)
                .caret(t.accent, t.selected)
                .on_edit(|s: &mut State| &mut s.preview.dom_query)
                .w_full()
                .h(28.0)
                .px(8.0)
                .fill(t.canvas)
                .border(1.0, t.border)
                .radius(theme::RADIUS),
        );
        let query = p.dom_query.text.to_lowercase();
        let indexes: std::sync::Arc<Vec<usize>> = std::sync::Arc::new(
            p.dom
                .iter()
                .enumerate()
                .filter(|(_, n)| n.name.to_lowercase().contains(&query))
                .map(|(i, _)| i)
                .collect(),
        );
        let keys = indexes.clone();
        let nodes = col()
            .key("virtual-dom")
            .w_full()
            .growth(Default::default())
            .virtual_rows(
                indexes.len(),
                26.0,
                move |s: &State, i| dom_key(s, keys[i]).into(),
                move |s: &State, i| dom_row(s, indexes[i], t),
            );
        panel = panel
            .child(
                el().key("dom-tree")
                    .w_full()
                    .h(164.0)
                    .child(nodes)
                    .scroll(ScrollSpec::default()),
            )
            .child(rule(t));
        if let Some(id) = p.selected
            && let Some(node) = model.elements.get(id)
        {
            panel = panel.child(label(format!("<{}>", node.tag), t));
            panel = panel
                .child(authoring_field(
                    s,
                    "element-text",
                    "Text",
                    |s| &mut s.preview.text,
                    &p.text,
                    t,
                ))
                .child(
                    control("apply-text", "Apply text", &icons::CODE, false, t)
                        .on_press_tx(|s: &mut State, tx| s.apply_text(tx)),
                )
                .child(rule(t))
                .child(authoring_field(
                    s,
                    "attribute-name",
                    "Attribute",
                    |s| &mut s.preview.attribute,
                    &p.attribute,
                    t,
                ))
                .child(authoring_field(
                    s,
                    "attribute-value",
                    "Value",
                    |s| &mut s.preview.value,
                    &p.value,
                    t,
                ))
                .child(
                    control("apply-attribute", "Apply attribute", &icons::CODE, false, t)
                        .on_press_tx(|s: &mut State, tx| s.apply_attribute(tx)),
                )
                .child(rule(t))
                .child(muted("CSS · ELEMENT STYLE", t))
                .child(authoring_field(
                    s,
                    "css-name",
                    "Property",
                    |s| &mut s.preview.css_name,
                    &p.css_name,
                    t,
                ))
                .child(authoring_field(
                    s,
                    "css-value",
                    "CSS value",
                    |s| &mut s.preview.css_value,
                    &p.css_value,
                    t,
                ))
                .child(
                    control("apply-css", "Apply style", &icons::CODE, false, t)
                        .on_press_tx(|s: &mut State, tx| s.apply_css(tx)),
                );
            if !p.computed.is_empty() {
                panel = panel.child(rule(t)).child(muted("COMPUTED", t));
                for (name, value) in &p.computed {
                    panel =
                        panel.child(col().gap(2.0).child(muted(name, t)).child(label(value, t)));
                }
            }
        } else {
            panel = panel.child(muted("Select an element in the canvas or tree.", t));
        }
    }
    panel.scroll(ScrollSpec::default())
}

fn properties(s: &State, t: Theme) -> El {
    if s.preview.mode != Mode::Code && s.preview_index().is_some() {
        return authoring_properties(s, t);
    }
    let doc = &s.docs[s.active];
    let mut panel = col()
        .key("properties")
        .w_full()
        .h_full()
        .padding(16.0)
        .gap(15.0)
        .fill(t.panel)
        .child(muted("DOCUMENT", t))
        .child(label(&doc.name, t))
        .child(rule(t));
    for (name, value) in [
        ("Language", doc.language().to_string()),
        ("Encoding", "UTF-8".into()),
        (
            "Line endings",
            if doc.saved.contains("\r\n") {
                "CRLF"
            } else {
                "LF"
            }
            .into(),
        ),
        (
            "Lines",
            (doc.edit.text.bytes().filter(|b| *b == b'\n').count() + 1).to_string(),
        ),
    ] {
        panel = panel.child(col().gap(4.0).child(muted(name, t)).child(label(value, t)));
    }
    if matches!(
        formats::for_filename(&doc.name).map(|f| f.syntax),
        Some("html")
    ) {
        panel = panel.child(rule(t)).child(muted("INSERT HTML", t));
        for (key, name, snippet) in [
            ("heading", "Heading", "<h1>Heading</h1>"),
            ("paragraph", "Paragraph", "<p>Paragraph</p>"),
            ("link", "Link", "<a href=\"page.html\">Link</a>"),
            (
                "image",
                "Image",
                "<img src=\"image.png\" alt=\"Description\">",
            ),
            (
                "table",
                "Table",
                "<table>\n    <tr><th>Heading</th></tr>\n    <tr><td>Cell</td></tr>\n</table>",
            ),
        ] {
            panel = panel.child(
                control(format!("insert-{key}"), name, &icons::PLUS, false, t)
                    .w_full()
                    .on_press(move |s: &mut State| {
                        s.docs[s.active].edit.insert(snippet);
                        s.checkpoint_active();
                    }),
            );
        }
    }
    panel
        .child(space())
        .child(
            control("word-wrap", "Word wrap", &icons::CODE, s.wrap, t)
                .w_full()
                .on_press(|s: &mut State| s.wrap = !s.wrap),
        )
        .scroll(ScrollSpec::default())
}

fn overlays(s: &State, t: Theme, height: f32) -> Vec<El> {
    let mut layers = Vec::new();
    if s.palette {
        let mut body = col().w_full().gap(4.0).padding(12.0);
        if s.palette {
            body = body.child(
                row()
                    .w_full()
                    .h(38.0)
                    .px(10.0)
                    .fill(t.canvas)
                    .radius(6.0)
                    .center_y()
                    .child(
                        rune::text_input(&s.palette_query, theme::BODY)
                            .key("palette-input")
                            .label("Find a command")
                            .placeholder("Type a command…", t.muted)
                            .color(t.text)
                            .caret(t.accent, t.selected)
                            .on_edit(|s: &mut State| &mut s.palette_query)
                            .w_full(),
                    ),
            );
        }
        let mut results = col().w_full().gap(4.0);
        let query = s.palette_query.text.to_lowercase();
        let mut count = 0;
        for command in COMMANDS.iter().filter(|c| {
            if s.palette {
                c.title.to_lowercase().contains(&query)
            } else {
                false
            }
        }) {
            count += 1;
            let action = command.action;
            results = results.child(
                row()
                    .key(format!("command-{}", command.id))
                    .role("button")
                    .label(command.title)
                    .focusable(true)
                    .w_full()
                    .h(34.0)
                    .px(10.0)
                    .gap(16.0)
                    .center_y()
                    .radius(5.0)
                    .hover_fill(t.hover)
                    .motion(theme::MOTION)
                    .child(label(command.title, t))
                    .child(space())
                    .child(muted(command.shortcut, t))
                    .on_press_tx(move |s: &mut State, tx| commands::execute(s, action, tx)),
            );
        }
        if count == 0 {
            results = results.child(muted("No matching commands", t));
        }
        Dialog::new("commands", "Commands")
            .open(true)
            .width(540.0)
            .height((height - 120.0).clamp(300.0, 580.0))
            .child(
                body.grow(1.0)
                    .min_h(0.0)
                    .child(results.grow(1.0).min_h(0.0).scroll(ScrollSpec::default())),
            )
            .on_close(|s: &mut State| {
                s.palette = false;
                s.menu = None;
            })
            .build(&t.kit(), &mut layers);
    }
    if let Some(intent) = s.closing {
        let saving = s.docs.iter().any(|d| d.saving);
        let body = col()
            .w_full()
            .padding(20.0)
            .gap(16.0)
            .child(
                label(
                    if saving {
                        "A file is still being saved. Wait for it to finish."
                    } else {
                        "Save your work before closing, or discard your changes."
                    },
                    t,
                )
                .wrap(),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(space())
                    .child(
                        control("cancel-close", "Keep editing", &icons::CODE, false, t)
                            .on_press(|s: &mut State| s.cancel_close()),
                    )
                    .child(
                        control("save-close", "Save and close", &icons::SAVE, true, t)
                            .disabled(saving)
                            .on_press_tx(State::save_and_close),
                    )
                    .child(
                        control("discard-close", "Discard changes", &icons::CLOSE, false, t)
                            .disabled(saving)
                            .on_press_tx(move |s: &mut State, tx| match intent {
                                CloseIntent::Tab(id) => s.remove(id),
                                CloseIntent::Window => {
                                    s.discard_and_exit(tx);
                                }
                            }),
                    ),
            );
        Dialog::new("unsaved", "Unsaved changes")
            .open(true)
            .width(520.0)
            .fit()
            .click_outside(false)
            .child(body)
            .on_close(|s: &mut State| s.closing = None)
            .build(&t.kit(), &mut layers);
    }
    layers
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    s.preview_visibility();
    let t = Theme::new(!s.session.light);
    cx.foreground(t.text);
    cx.press_on_return();
    cx.tab_into_view();
    cx.focus_ring(2.0, 1.5, t.accent);
    cx.reduced_motion(s.session.reduced_motion || cx.system_reduced_motion());
    let (width, height) = cx.window_size();
    let home = s.home || s.docs.is_empty();
    let mut work = if home {
        welcome(s, t, width)
    } else {
        editor(s, t, height)
    };
    let authoring = !home && s.preview_index().is_some() && s.preview.mode != Mode::Code;
    if !home && s.right && (width >= 1100.0 || authoring) {
        work = SplitPane::new(SplitAxis::Horizontal, s.right_ratio, work, properties(s, t))
            .key("properties-split")
            .min_sizes(420.0, 200.0)
            .on_change(|s: &mut State, ratio| s.right_ratio = ratio)
            .build(&t.kit());
    }
    if s.left && !(authoring && s.right && width < 1100.0) {
        if home {
            work = row()
                .w_full()
                .h_full()
                .child(sidebar(s, t).w(if width >= 1000.0 { 218.0 } else { 190.0 }))
                .child(el().w(1.0).h_full().fill(t.border))
                .child(work.grow(1.0).min_w(0.0));
        } else {
            work = SplitPane::new(SplitAxis::Horizontal, s.left_ratio, sidebar(s, t), work)
                .key("explorer-split")
                .min_sizes(175.0, 430.0)
                .on_change(|s: &mut State, ratio| s.left_ratio = ratio)
                .build(&t.kit());
        }
    }
    let status = row()
        .key("status-bar")
        .role("status")
        .w_full()
        .h(28.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .fill(t.panel)
        .child(icon(&icons::CIRCLE, 8.0).color(if s.error { t.danger } else { t.accent }))
        .child(
            text(&s.status)
                .font(theme::LABEL)
                .color(if s.error { t.danger } else { t.muted })
                .min_w(0.0),
        )
        .child(space())
        .child(muted(if home { "Local workspace" } else { "UTF-8" }, t))
        .child(
            icon_button(
                "toggle-files",
                "Toggle file explorer",
                &icons::PANEL,
                s.left,
                t,
            )
            .size(24.0, 24.0)
            .on_press(|s: &mut State| s.left = !s.left),
        );
    let mut layers = overlays(s, t, height);
    let toolbar = topbar(s, t, width, &mut layers);
    let base = col()
        .key("webryft")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(toolbar)
        .child(rule(t))
        .child(
            work.key(if home {
                "welcome-page"
            } else {
                "workspace-page"
            })
            .grow(1.0)
            .min_h(0.0)
            .transition(Transition::opacity()),
        )
        .child(rule(t))
        .child(status);
    el().w_full().h_full().child(base).children(layers)
}
