#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::widget::{Space, button, column, container, row, scrollable, text, text_editor};
use std::path::{Path, PathBuf};
use websmith_core::local::{self, Entry};
use websmith_ui::formats::{self, FORMATS};

mod capture;
mod home;
mod icons;
mod storage;
use iced::{Background, Border, Color, Element, Font, Length, Theme};

fn main() -> iced::Result {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next();
    let editor_capture = mode.as_deref() == Some(std::ffi::OsStr::new("--capture-editor"));
    let capture = if editor_capture
        || mode.as_deref() == Some(std::ffi::OsStr::new("--capture-home"))
    {
        args.next().map(PathBuf::from)
    } else {
        None
    };
    iced::application("Websmith", Workspace::update, Workspace::view)
        .theme(|_| Theme::Dark)
        .window_size((1320.0, 850.0))
        .run_with(move || {
            let mut workspace = Workspace::default();
            let task = match capture {
                Some(path) => {
                    workspace.recent.clear();
                    if editor_capture {
                        workspace.create(0);
                    }
                    iced::Task::perform(
                        async move {
                            std::thread::sleep(std::time::Duration::from_millis(1500));
                            path
                        },
                        Message::Capture,
                    )
                }
                None => iced::Task::none(),
            };
            (workspace, task)
        })
}

const CHROME: u32 = 0x20242b;
const PANEL: u32 = 0x262b33;
const CANVAS: u32 = 0x191c22;
const TEXT: u32 = 0xe8ebf2;
const MUTED: u32 = 0xa1aaba;
const ACCENT: u32 = 0x91b8ff;

fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn surface(fill: u32) -> container::Style {
    container::Style {
        background: Some(Background::Color(rgb(fill))),
        text_color: Some(rgb(TEXT)),
        ..Default::default()
    }
}

fn control<'a>(
    label: impl Into<String>,
    active: bool,
    action: Option<Message>,
) -> button::Button<'a, Message> {
    control_content(text(label.into()).size(13), active, action)
}

fn control_content<'a>(
    content: impl Into<Element<'a, Message>>,
    active: bool,
    action: Option<Message>,
) -> button::Button<'a, Message> {
    let item = button(content)
        .padding([5, 9])
        .style(move |_, status| {
            let disabled = matches!(status, button::Status::Disabled);
            let fill = if active {
                Some(Background::Color(rgb(0x34465a)))
            } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                Some(Background::Color(rgb(0x393e47)))
            } else {
                None
            };
            button::Style {
                background: fill,
                text_color: rgb(if disabled {
                    MUTED
                } else if active {
                    ACCENT
                } else {
                    TEXT
                }),
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
    match action {
        Some(message) => item.on_press(message),
        None => item,
    }
}

fn file_icon(name: &str) -> Element<'static, Message> {
    formats::for_filename(name).map_or_else(
        || icons::format("txt", MUTED, 16),
        |format| icons::format(format.extension, format.color, 16),
    )
}

fn file_control(
    name: &str,
    directory: bool,
    active: bool,
    message: Message,
) -> button::Button<'static, Message> {
    let icon = if directory {
        icons::navigation("folder", 16)
    } else {
        file_icon(name)
    };
    let content = row![icon, text(name.to_owned()).size(13)]
        .spacing(8)
        .align_y(iced::Alignment::Center);
    control_content(content, active, Some(message))
}

fn header(label: &str) -> Element<'_, Message> {
    container(text(label).size(13))
        .width(Length::Fill)
        .padding([7, 10])
        .style(|_| surface(CHROME))
        .into()
}

fn hint(label: &str) -> Element<'_, Message> {
    container(text(label).size(12).color(rgb(MUTED)))
        .padding(10)
        .width(Length::Fill)
        .into()
}

fn horizontal_line<'a>() -> Element<'a, Message> {
    container(Space::with_height(1))
        .width(Length::Fill)
        .style(|_| surface(0x3a3f47))
        .into()
}

struct Document {
    title: String,
    content: text_editor::Content,
    path: Option<PathBuf>,
    original: String,
    initial_editor: String,
}

struct Workspace {
    documents: Vec<Document>,
    home: bool,
    all_formats: bool,
    query: String,
    project: Option<PathBuf>,
    folder: Option<PathBuf>,
    entries: Vec<Entry>,
    recent: Vec<PathBuf>,
    active: usize,
    menu: Option<usize>,
    css: bool,
    styles: bool,
    left: bool,
    right: bool,
    status: String,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            documents: Vec::new(),
            home: true,
            all_formats: false,
            query: String::new(),
            project: None,
            folder: None,
            entries: Vec::new(),
            recent: storage::load_recent(),
            active: 0,
            menu: None,
            css: false,
            styles: false,
            left: true,
            right: true,
            status: "Ready".into(),
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    Capture(PathBuf),
    Captured(PathBuf, iced::window::Screenshot),
    Menu(usize),
    New,
    Home,
    Search(String),
    Create(usize),
    Open,
    Save(bool),
    OpenProject,
    NewProject(bool),
    Recent(PathBuf),
    Browse(PathBuf),
    OpenPath(PathBuf),
    Parent,
    Resume,
    Close,
    Select(usize),
    Edit(text_editor::Action),
    Properties(bool),
    Styles(bool),
    ToggleLeft,
    ToggleRight,
    About,
}

fn action(command: &str) -> Option<Message> {
    match command {
        "New" => Some(Message::New),
        "Home" => Some(Message::Home),
        "Open" => Some(Message::Open),
        "Save" => Some(Message::Save(false)),
        "Save As" => Some(Message::Save(true)),
        "Close" => Some(Message::Close),
        "New Site" => Some(Message::NewProject(true)),
        "Open Site" => Some(Message::OpenProject),
        "Folder List" => Some(Message::ToggleLeft),
        "Toolbox" => Some(Message::ToggleRight),
        "About Websmith" => Some(Message::About),
        _ => None,
    }
}

impl Workspace {
    fn update(&mut self, message: Message) -> iced::Task<Message> {
        if let Message::Menu(i) = &message {
            self.menu = if self.menu == Some(*i) {
                None
            } else {
                Some(*i)
            };
            return iced::Task::none();
        }
        self.menu = None;
        match message {
            Message::Capture(path) => {
                return iced::window::get_latest().then(move |id| match id {
                    Some(id) => {
                        let path = path.clone();
                        iced::window::screenshot(id)
                            .map(move |shot| Message::Captured(path.clone(), shot))
                    }
                    None => iced::exit(),
                });
            }
            Message::Captured(path, shot) => {
                if let Err(error) = capture::save(&path, &shot) {
                    eprintln!("Screenshot failed: {error}");
                }
                return iced::exit();
            }
            Message::Menu(_) => {}
            Message::New => {
                self.home = true;
                self.all_formats = true;
                self.query.clear();
            }
            Message::Home => {
                self.home = true;
                self.all_formats = false;
                self.query.clear();
            }
            Message::Search(query) => self.query = query,
            Message::Create(index) => self.create(index),
            Message::Open => {
                if let Some(path) = self.dialog().pick_file() {
                    self.open(path);
                }
            }
            Message::Save(as_new) => self.save(as_new),
            Message::OpenProject => {
                if let Some(path) = self.dialog().pick_folder() {
                    self.set_project(path);
                }
            }
            Message::NewProject(static_site) => {
                if let Some(path) = self.dialog().pick_folder() {
                    if static_site {
                        match local::create_static_site(&path) {
                            Ok(()) => {
                                self.set_project(path.clone());
                                self.open(path.join("index.html"));
                            }
                            Err(error) => self.status = error.to_string(),
                        }
                    } else {
                        self.set_project(path);
                    }
                }
            }
            Message::Recent(path) => self.set_project(path),
            Message::Browse(path) => self.browse(path),
            Message::OpenPath(path) => self.open(path),
            Message::Parent => {
                if let Some(folder) = &self.folder
                    && self.project.as_ref() != Some(folder)
                    && let Some(parent) = folder.parent()
                {
                    self.browse(parent.to_path_buf());
                }
            }
            Message::Resume => self.home = false,
            Message::Close => self.close(),
            Message::Select(i) => {
                self.active = i;
                self.home = false;
            }
            Message::Edit(action) => self.documents[self.active].content.perform(action),
            Message::Properties(css) => self.css = css,
            Message::Styles(styles) => self.styles = styles,
            Message::ToggleLeft => self.left = !self.left,
            Message::ToggleRight => self.right = !self.right,
            Message::About => self.status = "Websmith 0.1.0 | Development preview".into(),
        }
        iced::Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if self.home || self.documents.is_empty() {
            return self.home_view();
        }
        let mut menus = row![].spacing(1);
        for (i, (name, _)) in websmith_ui::MENUS.iter().enumerate() {
            let item = control(*name, self.menu == Some(i), Some(Message::Menu(i)));
            menus = menus.push(item);
        }
        let menu_bar = container(menus)
            .padding([2, 5])
            .width(Length::Fill)
            .style(|_| surface(CHROME));

        let toolbar = row![
            control("Home", false, Some(Message::Home)),
            control("+ New", false, Some(Message::New)),
            control("Open", false, Some(Message::Open)),
            control("Save", false, Some(Message::Save(false))),
            text("|").color(rgb(MUTED)),
            control("Undo", false, None),
            control("Redo", false, None),
            text("|").color(rgb(MUTED)),
            control("Paragraph", false, None),
            control("Font", false, None),
            control("Size", false, None),
            control("B", false, None),
            control("I", false, None),
            control("U", false, None),
            control("Link", false, None),
            control("Image", false, None),
            control("Table", false, None),
            Space::with_width(Length::Fill),
            control("Files", self.left, Some(Message::ToggleLeft)),
            control("Toolbox", self.right, Some(Message::ToggleRight))
        ]
        .spacing(3)
        .align_y(iced::Alignment::Center);
        let toolbar = container(toolbar)
            .padding([3, 5])
            .width(Length::Fill)
            .style(|_| surface(PANEL));

        let mut files = column![header("Folder List")].spacing(3);
        files = files.push(self.project_browser());
        files = files.push(hint("Open documents"));
        let mut tabs = row![].spacing(2);
        for (i, doc) in self.documents.iter().enumerate() {
            let active = self.active == i;
            let item = file_control(&doc.title, false, active, Message::Select(i));
            files = files.push(item.width(Length::Fill));
            tabs = tabs.push(file_control(&doc.title, false, active, Message::Select(i)));
        }
        let left = container(column![
            scrollable(files).height(Length::Fill),
            horizontal_line(),
            row![
                control(
                    "Tag Properties",
                    !self.css,
                    Some(Message::Properties(false))
                ),
                control("CSS Properties", self.css, Some(Message::Properties(true)))
            ],
            horizontal_line(),
            hint("Inspector unavailable in this preview."),
            Space::with_height(Length::Fill)
        ])
        .width(230)
        .height(Length::Fill)
        .style(|_| surface(PANEL));

        let document = &self.documents[self.active];
        let editor = text_editor(&document.content)
            .font(Font::MONOSPACE)
            .size(14)
            .padding(12)
            .height(Length::Fill)
            .highlight(document.syntax(), iced::highlighter::Theme::Base16Ocean)
            .on_action(Message::Edit);
        let modes = row![
            control("Design", false, None),
            control("Split", false, None),
            control("Code", true, None),
            Space::with_width(Length::Fill),
            text(document.language()).size(12).color(rgb(MUTED)),
            control("Close", false, Some(Message::Close))
        ]
        .align_y(iced::Alignment::Center);
        let center = column![
            container(tabs)
                .padding([3, 5])
                .width(Length::Fill)
                .style(|_| surface(PANEL)),
            horizontal_line(),
            editor,
            horizontal_line(),
            container(modes)
                .padding([4, 7])
                .width(Length::Fill)
                .style(|_| surface(PANEL))
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        let mut tools = column![header("Toolbox"), hint("HTML elements")].spacing(2);
        for label in [
            "Paragraph",
            "Heading",
            "Hyperlink",
            "Image",
            "Table",
            "Form",
            "Text input",
            "Button",
        ] {
            tools = tools.push(control(label, false, None).width(Length::Fill));
        }
        let right = container(column![
            container(tools).height(Length::Fill),
            horizontal_line(),
            row![
                control("Apply Styles", !self.styles, Some(Message::Styles(false))),
                control("Manage Styles", self.styles, Some(Message::Styles(true)))
            ],
            horizontal_line(),
            hint("Stylesheet tools unavailable in this preview."),
            Space::with_height(Length::Fill)
        ])
        .width(220)
        .height(Length::Fill)
        .style(|_| surface(PANEL));

        let mut work = row![].spacing(1).height(Length::Fill);
        if self.left {
            work = work.push(left);
        }
        work = work.push(center);
        if self.right {
            work = work.push(right);
        }
        let status = row![
            text(&self.status).size(12).color(rgb(MUTED)),
            Space::with_width(Length::Fill),
            text("Local editing  |  Development preview")
                .size(12)
                .color(rgb(MUTED))
        ];
        let status = container(status)
            .padding([5, 10])
            .width(Length::Fill)
            .style(|_| surface(CHROME));
        let root = column![
            menu_bar,
            horizontal_line(),
            toolbar,
            horizontal_line(),
            work,
            horizontal_line(),
            status
        ]
        .height(Length::Fill);
        let base = container(root)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| surface(CANVAS));

        if let Some(i) = self.menu {
            let mut commands = column![].spacing(1);
            for &command in websmith_ui::MENUS[i].1 {
                let item = control(command, false, action(command));
                commands = commands.push(item.width(Length::Fill));
            }
            let dropdown = container(commands)
                .padding(5)
                .width(190)
                .style(|_| container::Style {
                    border: Border {
                        color: rgb(0x454b54),
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..surface(PANEL)
                });
            // Anchor to the selected menu using the same approximate text widths.
            let offset: usize = websmith_ui::MENUS[..i]
                .iter()
                .map(|(name, _)| name.len() * 7 + 19)
                .sum();
            let overlay = column![
                Space::with_height(30),
                row![Space::with_width((offset + 5) as f32), dropdown]
            ];
            iced::widget::stack![base, overlay].into()
        } else {
            base.into()
        }
    }
}

impl Document {
    fn new(title: String, source: String, path: Option<PathBuf>) -> Self {
        let content = text_editor::Content::with_text(&source);
        let initial_editor = content.text();
        Self {
            title,
            content,
            path,
            original: source,
            initial_editor,
        }
    }

    fn source(&self) -> String {
        let edited = self.content.text();
        if edited == self.initial_editor {
            return self.original.clone();
        }
        if self.original.contains("\r\n") {
            edited.replace('\n', "\r\n")
        } else {
            edited
        }
    }

    fn dirty(&self) -> bool {
        self.content.text() != self.initial_editor
    }

    fn syntax(&self) -> &'static str {
        formats::for_filename(&self.title).map_or("txt", |format| format.syntax)
    }

    fn language(&self) -> &'static str {
        formats::for_filename(&self.title).map_or("Plain text", |format| format.name)
    }
}

impl Workspace {
    fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.folder {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        }
    }

    fn create(&mut self, index: usize) {
        let format = &FORMATS[index];
        let title = formats::untitled(format, self.documents.len() + 1);
        self.documents
            .push(Document::new(title, format.starter.into(), None));
        self.active = self.documents.len() - 1;
        self.home = false;
        self.status = "New document".into();
    }

    fn open(&mut self, path: PathBuf) {
        let path = path.canonicalize().unwrap_or(path);
        if let Some(index) = self
            .documents
            .iter()
            .position(|doc| doc.path.as_ref() == Some(&path))
        {
            self.active = index;
            self.home = false;
            return;
        }
        match local::read_text(&path) {
            Ok(source) => {
                let title = filename(&path);
                self.documents
                    .push(Document::new(title, source, Some(path)));
                self.active = self.documents.len() - 1;
                self.home = false;
                self.status = "Document opened".into();
            }
            Err(error) => self.status = format!("Open failed: {error}"),
        }
    }

    fn save(&mut self, as_new: bool) {
        let Some(doc) = self.documents.get(self.active) else {
            return;
        };
        let path = match (&doc.path, as_new) {
            (Some(path), false) => path.clone(),
            _ => {
                let dialog = self.dialog().set_file_name(&doc.title);
                let Some(path) = dialog.save_file() else {
                    return;
                };
                path
            }
        };
        let path = path.canonicalize().unwrap_or(path);
        if self
            .documents
            .iter()
            .enumerate()
            .any(|(index, other)| index != self.active && other.path.as_ref() == Some(&path))
        {
            self.status = "That file is already open in another tab".into();
            return;
        }
        let doc = &mut self.documents[self.active];
        if doc.path.as_ref() == Some(&path) {
            match local::read_text(&path) {
                Ok(source) if source == doc.original => {}
                _ => {
                    self.status = "File changed on disk. Use Save As to keep your edits.".into();
                    return;
                }
            }
        }
        let source = doc.source();
        match std::fs::write(&path, &source) {
            Ok(()) => {
                doc.title = filename(&path);
                doc.path = Some(path.canonicalize().unwrap_or(path));
                doc.original = source;
                doc.initial_editor = doc.content.text();
                self.status = "Saved".into();
                self.refresh_folder();
            }
            Err(error) => self.status = format!("Save failed: {error}"),
        }
    }

    fn close(&mut self) {
        let Some(doc) = self.documents.get(self.active) else {
            return;
        };
        if (doc.path.is_none() || doc.dirty())
            && rfd::MessageDialog::new()
                .set_title("Discard unsaved document?")
                .set_description("Unsaved changes will be lost.")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }
        self.documents.remove(self.active);
        self.active = self.active.min(self.documents.len().saturating_sub(1));
        self.home = self.documents.is_empty();
    }

    fn set_project(&mut self, path: PathBuf) {
        let path = path.canonicalize().unwrap_or(path);
        match local::entries(&path) {
            Ok(entries) => {
                self.entries = entries;
                self.project = Some(path.clone());
                self.folder = Some(path.clone());
                self.recent.retain(|other| other != &path);
                self.recent.insert(0, path);
                self.recent.truncate(12);
                storage::save_recent(&self.recent);
                self.status = "Project opened".into();
                if !self.documents.is_empty() {
                    self.home = false;
                }
            }
            Err(error) => self.status = format!("Project failed: {error}"),
        }
    }

    fn browse(&mut self, path: PathBuf) {
        match local::entries(&path) {
            Ok(entries) => {
                self.entries = entries;
                self.folder = Some(path);
            }
            Err(error) => self.status = format!("Folder failed: {error}"),
        }
    }

    fn refresh_folder(&mut self) {
        if let Some(folder) = self.folder.clone() {
            self.browse(folder);
        }
    }

    fn project_browser(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(3);
        if let Some(folder) = &self.folder {
            list = list.push(text(filename(folder)).size(13));
            if self.project.as_ref() != Some(folder) {
                list = list.push(control("..  Parent", false, Some(Message::Parent)));
            }
            for entry in &self.entries {
                let name = filename(&entry.path);
                let action = if entry.directory {
                    Message::Browse(entry.path.clone())
                } else {
                    Message::OpenPath(entry.path.clone())
                };
                list = list.push(
                    file_control(&name, entry.directory, false, action).width(Length::Fill),
                );
            }
        } else {
            list = list.push(control("Open project", false, Some(Message::OpenProject)));
        }
        list.into()
    }
}

fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}
