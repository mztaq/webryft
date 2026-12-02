#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::widget::{button, column, container, row, text, text_editor};
use iced::{Element, Length, Theme};

fn main() -> iced::Result {
    iced::application("Websmith", Workspace::update, Workspace::view)
        .theme(|_| Theme::Dark)
        .window_size((1200.0, 800.0))
        .run()
}

struct Document {
    title: String,
    content: text_editor::Content,
}

struct Workspace {
    documents: Vec<Document>,
    active: usize,
    menu: Option<usize>,
    status: String,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            documents: vec![Document {
                title: "Untitled-1.html".into(),
                content: text_editor::Content::with_text(
                    "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <title>Untitled</title>\n</head>\n<body>\n\n</body>\n</html>\n",
                ),
            }],
            active: 0,
            menu: None,
            status: "Development preview | Code editing only".into(),
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    Menu(usize),
    Command(&'static str),
    Select(usize),
    Edit(text_editor::Action),
}

impl Workspace {
    fn update(&mut self, message: Message) {
        match message {
            Message::Menu(i) => self.menu = if self.menu == Some(i) { None } else { Some(i) },
            Message::Command(command) => {
                self.menu = None;
                match command {
                    "New" => {
                        self.documents.push(Document {
                            title: format!("Untitled-{}.html", self.documents.len() + 1),
                            content: text_editor::Content::new(),
                        });
                        self.active = self.documents.len() - 1;
                    }
                    "Code" => self.status = "Code view".into(),
                    "About Websmith" => self.status = "Websmith 0.1.0 | Native Rust preview".into(),
                    _ => self.status = format!("{command}: not implemented yet"),
                }
            }
            Message::Select(i) => self.active = i,
            Message::Edit(action) => self.documents[self.active].content.perform(action),
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let mut menus = row![].spacing(2);
        for (i, (name, _)) in websmith_ui::MENUS.iter().enumerate() {
            menus = menus.push(button(text(*name)).on_press(Message::Menu(i)));
        }
        let mut root = column![menus].spacing(6).padding(8);
        if let Some(i) = self.menu {
            let mut commands = column![].spacing(4);
            for command in websmith_ui::MENUS[i].1 {
                commands =
                    commands.push(button(text(*command)).on_press(Message::Command(command)));
            }
            root = root.push(commands);
        }

        let mut tabs = row![].spacing(4);
        let mut files = column![text("Files").size(18)].spacing(5);
        for (i, doc) in self.documents.iter().enumerate() {
            tabs = tabs.push(button(text(doc.title.as_str())).on_press(Message::Select(i)));
            files = files.push(button(text(doc.title.as_str())).on_press(Message::Select(i)));
        }
        let toolbar = row![
            button("New").on_press(Message::Command("New")),
            button("Code").on_press(Message::Command("Code")),
            button("Split"),
            button("Design"),
            button("Live")
        ]
        .spacing(4);
        let editor = text_editor(&self.documents[self.active].content)
            .on_action(Message::Edit)
            .height(Length::Fill);
        let properties =
            column![text("Properties").size(18), text("Not implemented yet")].spacing(8);
        root.push(toolbar)
            .push(
                row![
                    container(files).width(180),
                    column![tabs, editor].spacing(5).width(Length::Fill),
                    container(properties).width(200)
                ]
                .spacing(8)
                .height(Length::Fill),
            )
            .push(text(&self.status).size(13))
            .into()
    }
}
