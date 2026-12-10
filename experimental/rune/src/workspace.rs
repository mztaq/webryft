//! Native views. State and commands own application behaviour.
use crate::{
    authoring::{INSERTS, ToolPanel},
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

fn topbar(s: &State, t: Theme, chrome: rune::ChromeInsets, layers: &mut Vec<El>) -> El {
    let mut bar = row()
        .key("app-toolbar")
        .w_full()
        .h(44.0)
        .pl(14.0 + chrome.leading)
        .pr(10.0 + chrome.trailing)
        .gap(5.0)
        .center_y()
        .fill(t.panel)
        .window_drag()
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
    for name in ["File", "Edit", "Insert", "View", "Preferences"] {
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
        if name == "Insert" {
            for item in INSERTS {
                let key = item.key;
                menu = menu.item(
                    MenuItem::new(item.name)
                        .icon(item.icon)
                        .key(format!("menu-insert-{key}"))
                        .disabled(
                            s.home
                                || s.docs.get(s.active).is_none_or(|d| d.language() != "HTML")
                                || s.preview.mode == Mode::Live,
                        )
                        .on_select_tx(move |s: &mut State, tx| s.insert_item(key, tx)),
                );
            }
        }
        menus = menus.menu(MenubarMenu::new(name, menu));
    }
    bar = bar.child(menus.build(&t.kit(), layers));
    bar = bar.child(space()).child(
        icon_button("home", "Home", &icons::HOME, s.home, t)
            .on_press(|s: &mut State| s.home = true),
    );
    bar.child(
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
    let panel = col()
        .key("explorer")
        .h_full()
        .w_full()
        .min_w(0.0)
        .fill(t.panel)
        .padding(12.0)
        .gap(6.0)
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
    panel.child(files.grow(1.0).min_h(0.0).scroll(ScrollSpec::default()))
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

fn home_page(s: &State, t: Theme, width: f32) -> El {
    let inset = if width > 1100.0 { 42.0 } else { 24.0 };
    let columns = if width >= 1150.0 { 3 } else { 2 };
    let mut page = col()
        .key("home-content")
        .w_full()
        .gap(22.0)
        .padding(inset)
        .child(
            text("Home")
                .font(TextStyle {
                    size: 28.0,
                    weight: 600.0,
                    ..theme::BODY
                })
                .color(t.text),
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
    let syntax_diagnostic = s
        .performance
        .as_ref()
        .is_some_and(|p| p.syntax_diagnostic());
    // Keep the same keyed editor subtree in every view. Removing it drops Rune's
    // paragraph layouts and scroll state; remounting large Unicode files then
    // shapes the entire document again. TextEdit hashes all selection/IME state.
    let source = rune::memo(
        format!("source-{}", doc.id),
        (
            &doc.edit,
            &doc.name,
            t.kit().dark,
            s.wrap,
            height.to_bits(),
            syntax,
            syntax_diagnostic,
        ),
        || {
            CodeEditor::new(&doc.edit)
                .style(TextStyle {
                    size: 14.0,
                    ..t.kit().ty.mono
                })
                .label(format!("{} source", doc.name))
                .language(if syntax_diagnostic { "text" } else { syntax })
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
                .min_w(0.0)
        },
    );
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
    let code_only = s.preview_index().is_none() || s.preview.mode == Mode::Code;
    let split = !code_only && s.preview.mode == Mode::Split;
    let show_source = code_only || split;
    let source = if show_source {
        source
    } else {
        source.opacity(0.0).disabled(true).a11y_hidden()
    };
    let canvas = if code_only {
        canvas.opacity(0.0).a11y_hidden()
    } else {
        canvas
    };
    let ratio = if code_only {
        1.0
    } else if split {
        s.preview.split
    } else {
        0.0
    };
    let mut pane = SplitPane::new(SplitAxis::Horizontal, ratio, source, canvas)
        .key("source-preview")
        .divider_width(if split { 1.0 } else { 0.0 })
        .handle_size(if split { 6.0 } else { 0.001 });
    if split {
        pane = pane.on_change(|s: &mut State, ratio| s.preview.split = ratio);
    }
    let body = pane.build(&t.kit());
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
                        "insert-tools",
                        "Insert",
                        &icons::PLUS,
                        s.right && s.tools == ToolPanel::Insert,
                        t,
                    )
                    .on_press_tx(|s: &mut State, tx| commands::execute(s, Action::Insert, tx)),
                )
                .child(
                    icon_button(
                        "format-code",
                        "Format code (Alt+Shift+F)",
                        &icons::FORMAT,
                        false,
                        t,
                    )
                    .disabled(!matches!(doc.language(), "HTML" | "CSS" | "JSON"))
                    .on_press_tx(|s: &mut State, tx| s.format_code(tx)),
                )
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
            .single_line()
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

fn authoring_properties(s: &State, t: Theme) -> El {
    let p = &s.preview;
    let mut panel = col()
        .key("properties")
        .w_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(10.0);
    if p.mode == Mode::Code || p.mode == Mode::Live {
        return panel.child(muted("Select an element in Design or Split.", t));
    }
    let Some(node) = p.model.as_ref().and_then(|m| m.elements.get(p.selected?)) else {
        return panel
            .child(icon(&icons::DESIGN, 24.0).color(t.muted))
            .child(label("Select an element", t))
            .child(
                text("Double-click text to edit. Right-click for element actions.")
                    .font(theme::LABEL)
                    .color(t.muted)
                    .wrap(),
            );
    };
    panel = panel.child(
        row()
            .center_y()
            .gap(8.0)
            .child(icon(&icons::CODE, 16.0).color(t.accent))
            .child(label(format!("<{}>", node.tag), t))
            .child(space())
            .child(
                icon_button("element-source", "Edit source", &icons::CODE, false, t)
                    .on_press_tx(State::canvas_source),
            ),
    );
    if node.leaf && node.content.is_some() {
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
                control("apply-text", "Apply text", &icons::CHECK, false, t)
                    .on_press_tx(State::apply_text),
            );
    }
    panel = panel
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
            control(
                "apply-attribute",
                "Apply attribute",
                &icons::CHECK,
                false,
                t,
            )
            .on_press_tx(State::apply_attribute),
        )
        .child(rule(t))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(&icons::STYLE, 15.0).color(t.muted))
                .child(muted("STYLE", t)),
        )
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
            "Value",
            |s| &mut s.preview.css_value,
            &p.css_value,
            t,
        ))
        .child(
            control("apply-css", "Apply style", &icons::CHECK, false, t)
                .on_press_tx(State::apply_css),
        );
    panel
}

fn tools(s: &State, t: Theme) -> El {
    let mut panel = col()
        .key("tools")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.panel);
    panel = panel
        .child(
            row()
                .h(38.0)
                .px(8.0)
                .gap(3.0)
                .center_y()
                .child(
                    control(
                        "tools-insert",
                        "Insert",
                        &icons::PLUS,
                        s.tools == ToolPanel::Insert,
                        t,
                    )
                    .on_press(|s: &mut State| s.tools = ToolPanel::Insert),
                )
                .child(
                    icon_button(
                        "tools-properties",
                        "Properties",
                        &icons::STYLE,
                        s.tools == ToolPanel::Properties,
                        t,
                    )
                    .on_press(|s: &mut State| s.tools = ToolPanel::Properties),
                )
                .child(space())
                .child(
                    icon_button("close-tools", "Hide panel", &icons::CLOSE, false, t)
                        .on_press(|s: &mut State| s.right = false),
                ),
        )
        .child(rule(t));
    let content = if s.tools == ToolPanel::Properties {
        authoring_properties(s, t)
    } else {
        let can_insert = s.docs.get(s.active).is_some_and(|d| d.language() == "HTML")
            && s.preview.mode != Mode::Live;
        let mut items = col()
            .key("insert-catalogue")
            .w_full()
            .padding(12.0)
            .gap(3.0);
        let mut group = "";
        for item in INSERTS {
            if item.group != group {
                group = item.group;
                items = items
                    .child(el().h(9.0))
                    .child(muted(group.to_uppercase(), t))
                    .child(el().h(4.0));
            }
            let key = item.key;
            items = items.child(
                control(format!("insert-{key}"), item.name, item.icon, false, t)
                    .w_full()
                    .h(29.0)
                    .disabled(!can_insert)
                    .on_press_tx(move |s: &mut State, tx| s.insert_item(key, tx)),
            );
        }
        items
    };
    panel.child(content.grow(1.0).min_h(0.0).scroll(ScrollSpec::default()))
}

fn canvas_menu(s: &State, t: Theme, layers: &mut Vec<El>) {
    let node = s
        .preview
        .model
        .as_ref()
        .and_then(|m| m.elements.get(s.preview.selected?));
    let editable = node.is_some_and(|n| {
        n.leaf
            && n.content.is_some()
            && !matches!(n.tag.as_str(), "script" | "style" | "textarea" | "title")
    });
    let can_remove = s
        .preview
        .model
        .as_ref()
        .and_then(|m| m.element_range(s.preview.selected?).ok())
        .is_some();
    rune_kit::context_menu("canvas-context", el(), s.context)
        .item(
            MenuItem::new("Edit text")
                .key("context-text")
                .icon(&icons::TEXT)
                .disabled(!editable)
                .on_select(|s: &mut State| s.edit_canvas_text()),
        )
        .item(
            MenuItem::new("Properties")
                .key("context-properties")
                .icon(&icons::STYLE)
                .on_select(|s: &mut State| {
                    s.context = None;
                    s.tools = ToolPanel::Properties;
                    s.right = true;
                }),
        )
        .item(
            MenuItem::new("Edit source")
                .key("context-source")
                .icon(&icons::CODE)
                .on_select_tx(State::canvas_source),
        )
        .separator()
        .item(
            MenuItem::new("Insert paragraph after")
                .key("context-paragraph")
                .icon(&icons::PLUS)
                .on_select_tx(|s: &mut State, tx| s.insert_item("paragraph", tx)),
        )
        .item(
            MenuItem::new("Select parent")
                .key("context-parent")
                .icon(&icons::UP)
                .disabled(node.is_none_or(|n| n.parent.is_none()))
                .on_select(State::canvas_parent),
        )
        .item(
            MenuItem::new("Duplicate element")
                .key("context-duplicate")
                .icon(&icons::COPY)
                .disabled(!can_remove)
                .on_select_tx(|s: &mut State, tx| s.canvas_structure(true, tx)),
        )
        .item(
            MenuItem::new("Delete element")
                .key("context-delete")
                .icon(&icons::TRASH)
                .danger(true)
                .disabled(!can_remove)
                .on_select_tx(|s: &mut State, tx| s.canvas_structure(false, tx)),
        )
        .on_close(|s: &mut State| {
            if s.capture.is_some() {
                eprintln!("Canvas context dismissed");
            }
            s.context = None;
        })
        .build_overlay(&t.kit(), layers);
}

fn setting_row(
    key: &str,
    name: &str,
    description: &str,
    checked: bool,
    disabled: bool,
    change: fn(&mut State),
    t: Theme,
) -> El {
    row()
        .w_full()
        .gap(18.0)
        .center_y()
        .py(8.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(5.0)
                .child(label(name, t))
                .child(text(description).font(theme::LABEL).color(t.muted).wrap()),
        )
        .child(
            rune_kit::Switch::new(checked)
                .label(name)
                .hide_label()
                .flat()
                .disabled(disabled)
                .on_toggle(move |s: &mut State| {
                    change(s);
                    s.persist_preferences();
                    s.sync_presence();
                })
                .build(&t.kit())
                .key(key.to_owned())
                .min_w(40.0)
                .h(30.0),
        )
}

fn settings(s: &State, t: Theme, height: f32, layers: &mut Vec<El>) {
    let status = if s.session.exam_mode {
        "Off during exam mode"
    } else if !s.session.discord.enabled {
        "Off"
    } else {
        s.presence.status().label()
    };
    let body = col()
        .w_full()
        .padding(18.0)
        .gap(6.0)
        .child(muted("APPEARANCE", t))
        .child(setting_row(
            "setting-theme",
            "Light theme",
            "Switch the workspace appearance.",
            s.session.light,
            false,
            |s| s.session.light = !s.session.light,
            t,
        ))
        .child(setting_row(
            "setting-motion",
            "Reduced motion",
            "Reduce interface animations.",
            s.session.reduced_motion,
            false,
            |s| s.session.reduced_motion = !s.session.reduced_motion,
            t,
        ))
        .child(rule(t))
        .child(el().h(6.0))
        .child(
            row()
                .w_full()
                .center_y()
                .child(muted("DISCORD", t))
                .child(space())
                .child(muted(status, t)),
        )
        .child(setting_row(
            "setting-discord",
            "Discord Rich Presence",
            "Share editing mode, language and session time.",
            s.session.discord.enabled,
            s.session.exam_mode,
            |s| s.session.discord.enabled = !s.session.discord.enabled,
            t,
        ))
        .child(setting_row(
            "setting-filename",
            "Share file name",
            "Off by default. Folder paths and source are never shared.",
            s.session.discord.share_filename,
            false,
            |s| s.session.discord.share_filename = !s.session.discord.share_filename,
            t,
        ))
        .child(rule(t))
        .child(el().h(6.0))
        .child(setting_row(
            "setting-exam",
            "Exam mode",
            "Turns off Discord activity and connection attempts.",
            s.session.exam_mode,
            false,
            |s| s.session.exam_mode = !s.session.exam_mode,
            t,
        ));
    Dialog::new("settings", "Settings")
        .open(true)
        .width(540.0)
        .fit()
        .child(
            body.max_h((height - 150.0).max(220.0))
                .scroll(ScrollSpec::default()),
        )
        .on_close(|s: &mut State| s.settings = false)
        .build(&t.kit(), layers);
}

fn insert_switch(key: &str, name: &str, checked: bool, change: fn(&mut State), t: Theme) -> El {
    row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(label(name, t))
        .child(space())
        .child(
            rune_kit::Switch::new(checked)
                .label(name)
                .hide_label()
                .flat()
                .on_toggle(change)
                .build(&t.kit())
                .key(key.to_owned())
                .min_w(40.0)
                .h(30.0),
        )
}

fn insert_dialog(s: &State, t: Theme, height: f32, layers: &mut Vec<El>) {
    use crate::insertion::Kind;
    let d = &s.insertion;
    let mut body = col().w_full().padding(18.0).gap(14.0);
    let field =
        |key: &str,
         name: &str,
         edit: fn(&mut State) -> &mut rune::TextEdit,
         value: &rune::TextEdit| { authoring_field(s, key, name, edit, value, t) };
    match d.kind {
        Kind::Table => {
            body = body.child(
                row()
                    .w_full()
                    .gap(14.0)
                    .child(
                        field("insert-first", "Rows", |s| &mut s.insertion.first, &d.first)
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .child(
                        field(
                            "insert-second",
                            "Columns",
                            |s| &mut s.insertion.second,
                            &d.second,
                        )
                        .grow(1.0)
                        .min_w(0.0),
                    ),
            );
            let (rows, cols) = d.dimensions().unwrap_or((0, 0));
            let mut grid = col().gap(4.0);
            for r in 1..=6 {
                let mut line = row().gap(4.0);
                for c in 1..=8 {
                    line = line.child(
                        el().key(format!("table-grid-{r}-{c}"))
                            .role("button")
                            .label(format!("{r} rows, {c} columns"))
                            .help(format!("{r} × {c}"))
                            .focusable(true)
                            .size(24.0, 20.0)
                            .radius(3.0)
                            .border(
                                1.0,
                                if r <= rows && c <= cols {
                                    t.accent
                                } else {
                                    t.border
                                },
                            )
                            .fill(if r <= rows && c <= cols {
                                t.selected
                            } else {
                                t.canvas
                            })
                            .hover_fill(t.hover)
                            .press_scale(0.94)
                            .motion(theme::MOTION)
                            .on_press(move |s: &mut State| {
                                s.insertion.first = rune::TextEdit::new(r.to_string());
                                s.insertion.second = rune::TextEdit::new(c.to_string());
                                s.insertion.error = None;
                            }),
                    );
                }
                grid = grid.child(line);
            }
            body = body
                .child(
                    row().w_full().gap(20.0).center_y().child(grid).child(
                        col()
                            .gap(5.0)
                            .child(label(format!("{rows} × {cols}"), t))
                            .child(
                                text("Rows include the header.")
                                    .font(theme::LABEL)
                                    .color(t.muted)
                                    .wrap()
                                    .max_w(145.0),
                            ),
                    ),
                )
                .child(field(
                    "insert-third",
                    "Caption (optional)",
                    |s| &mut s.insertion.third,
                    &d.third,
                ))
                .child(
                    col()
                        .w_full()
                        .gap(4.0)
                        .child(insert_switch(
                            "table-header-row",
                            "Header row",
                            d.header_row,
                            |s| s.insertion.header_row = !s.insertion.header_row,
                            t,
                        ))
                        .child(insert_switch(
                            "table-header-column",
                            "Header column",
                            d.header_column,
                            |s| s.insertion.header_column = !s.insertion.header_column,
                            t,
                        )),
                );
        }
        Kind::Link | Kind::Email => {
            body = body
                .child(field(
                    "insert-first",
                    "Text",
                    |s| &mut s.insertion.first,
                    &d.first,
                ))
                .child(field(
                    "insert-second",
                    if d.kind == Kind::Email {
                        "Email address"
                    } else {
                        "Destination"
                    },
                    |s| &mut s.insertion.second,
                    &d.second,
                ));
            if d.kind == Kind::Link {
                body = body.child(insert_switch(
                    "insert-option",
                    "Open in a new tab",
                    d.option,
                    |s| s.insertion.option = !s.insertion.option,
                    t,
                ));
            }
        }
        Kind::Ordered | Kind::Unordered => {
            body = body
                .child(muted("Items · one per line", t))
                .child(
                    rune::text_input(&d.first, theme::BODY)
                        .key("insert-first")
                        .label("List items, one per line")
                        .color(t.text)
                        .caret(t.accent, t.selected)
                        .on_edit(|s: &mut State| &mut s.insertion.first)
                        .on_submit(|s: &mut State, _| s.insertion.first.insert("\n"))
                        .w_full()
                        .h(150.0)
                        .padding(8.0)
                        .fill(t.canvas)
                        .border(1.0, t.border)
                        .radius(theme::RADIUS),
                )
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .child(
                            control(
                                "list-unordered",
                                "Bulleted",
                                &icons::LIST,
                                d.kind == Kind::Unordered,
                                t,
                            )
                            .on_press(|s: &mut State| s.insertion.kind = Kind::Unordered),
                        )
                        .child(
                            control(
                                "list-ordered",
                                "Numbered",
                                &icons::LIST_ORDERED,
                                d.kind == Kind::Ordered,
                                t,
                            )
                            .on_press(|s: &mut State| s.insertion.kind = Kind::Ordered),
                        ),
                );
        }
        Kind::Image | Kind::Video | Kind::Audio => {
            if d.kind == Kind::Image {
                body = body
                    .child(field(
                        "insert-first",
                        "Alternative text",
                        |s| &mut s.insertion.first,
                        &d.first,
                    ))
                    .child(insert_switch(
                        "insert-option",
                        "Decorative image",
                        d.option,
                        |s| s.insertion.option = !s.insertion.option,
                        t,
                    ));
            }
            body = body.child(field(
                "insert-second",
                "Source",
                |s| &mut s.insertion.second,
                &d.second,
            ));
            if d.kind != Kind::Image {
                body = body.child(muted("Native playback controls are included.", t));
            }
        }
        Kind::Input => {
            body = body
                .child(field(
                    "insert-first",
                    "Label",
                    |s| &mut s.insertion.first,
                    &d.first,
                ))
                .child(field(
                    "insert-second",
                    "Field name",
                    |s| &mut s.insertion.second,
                    &d.second,
                ))
                .child(insert_switch(
                    "insert-option",
                    "Required",
                    d.option,
                    |s| s.insertion.option = !s.insertion.option,
                    t,
                ));
        }
        Kind::Button => {
            body = body
                .child(field(
                    "insert-first",
                    "Text",
                    |s| &mut s.insertion.first,
                    &d.first,
                ))
                .child(insert_switch(
                    "insert-option",
                    "Submit form",
                    d.option,
                    |s| s.insertion.option = !s.insertion.option,
                    t,
                ));
        }
        Kind::Form => {
            body = body
                .child(field(
                    "insert-first",
                    "Action URL (optional)",
                    |s| &mut s.insertion.first,
                    &d.first,
                ))
                .child(insert_switch(
                    "insert-option",
                    "Use POST",
                    d.option,
                    |s| s.insertion.option = !s.insertion.option,
                    t,
                ));
        }
    }
    if let Some(error) = &d.error {
        body = body.child(text(error).font(theme::LABEL).color(t.danger).wrap());
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .justify_end()
        .padding(12.0)
        .child(
            control("insert-cancel", "Cancel", &icons::CLOSE, false, t)
                .on_press(|s: &mut State| s.insertion.cancel()),
        )
        .child(
            control("insert-confirm", "Insert", &icons::PLUS, true, t)
                .default_button()
                .on_press_tx(|s: &mut State, tx| s.confirm_insert(tx)),
        );
    Dialog::new("insert-dialog", d.kind.title())
        .open(true)
        .width(460.0)
        .fit()
        .click_outside(false)
        .child(
            body.max_h((height - 170.0).max(200.0))
                .scroll(ScrollSpec::default()),
        )
        .footer(footer)
        .on_close(|s: &mut State| s.insertion.cancel())
        .build(&t.kit(), layers);
}

fn overlays(s: &State, t: Theme, height: f32) -> Vec<El> {
    let mut layers = Vec::new();
    canvas_menu(s, t, &mut layers);
    if s.insertion.is_open() {
        insert_dialog(s, t, height, &mut layers);
    }
    if s.settings {
        settings(s, t, height, &mut layers);
    }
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
    s.sync_presence();
    s.preview_visibility();
    let t = Theme::new(!s.session.light);
    cx.foreground(t.text);
    cx.caption_color(t.muted);
    cx.press_on_return();
    cx.tab_into_view();
    cx.focus_ring(2.0, 1.5, t.accent);
    cx.reduced_motion(s.session.reduced_motion || cx.system_reduced_motion());
    let (width, height) = cx.window_size();
    let home = s.home || s.docs.is_empty();
    let mut work = if home {
        home_page(s, t, width)
    } else {
        editor(s, t, height)
    };
    let authoring = !home && s.preview_index().is_some() && s.preview.mode != Mode::Code;
    if !home
        && s.right
        && (width >= 1100.0 || authoring)
        && s.docs.get(s.active).is_some_and(|d| d.language() == "HTML")
    {
        work = SplitPane::new(SplitAxis::Horizontal, s.right_ratio, work, tools(s, t))
            .key("properties-split")
            .min_sizes(420.0, 200.0)
            .on_change(|s: &mut State, ratio| s.right_ratio = ratio)
            .build(&t.kit());
    }
    if s.left && s.folder.is_some() && !(authoring && s.right && width < 1100.0) {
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
        .child(
            text(if s.error { &s.status } else { "" })
                .font(theme::LABEL)
                .color(if s.error { t.danger } else { t.muted })
                .min_w(0.0),
        )
        .child(space())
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
    let toolbar = topbar(s, t, cx.chrome_insets(), &mut layers);
    let base = col()
        .key("webryft")
        .w_full()
        .h_full()
        .fill(t.canvas)
        .child(toolbar)
        .child(rule(t))
        .child(
            work.key(if home { "home-page" } else { "workspace-page" })
                .grow(1.0)
                .min_h(0.0)
                .transition(Transition::opacity()),
        )
        .child(rule(t))
        .child(status);
    el().w_full().h_full().child(base).children(layers)
}
