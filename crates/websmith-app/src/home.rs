//! Welcome screen and file type picker.

use crate::{
    ACCENT, CANVAS, CHROME, MUTED, Message, TEXT, Workspace, formats, icons, rgb, surface,
};
use iced::widget::{Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Background, Border, Element, Length};
use websmith_ui::formats::FORMATS;

const TILE: u32 = 0x242830;
const EDGE: u32 = 0x373e49;
const HOVER: u32 = 0x303846;
const SIDEBAR: u32 = 0x20242b;

fn nav(label: &str, icon: &str, active: bool, message: Message) -> Element<'static, Message> {
    let content = row![icons::navigation(icon, 19), text(label.to_owned()).size(14)]
        .spacing(12)
        .align_y(Alignment::Center);
    button(content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_, status| button::Style {
            background: if active {
                Some(Background::Color(rgb(0x303c4f)))
            } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                Some(Background::Color(rgb(HOVER)))
            } else {
                None
            },
            text_color: rgb(if active { ACCENT } else { TEXT }),
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(message)
        .into()
}

fn tile_style(status: button::Status) -> button::Style {
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        background: Some(Background::Color(rgb(if hovered { HOVER } else { TILE }))),
        text_color: rgb(TEXT),
        border: Border {
            color: rgb(if hovered { 0x647a9c } else { EDGE }),
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

fn format_tile(index: usize, format: &formats::Format) -> Element<'static, Message> {
    let ext = match format.extension {
        "Dockerfile" => "Dockerfile".into(),
        value => format!(".{value}"),
    };
    let labels = column![
        text(format.name).size(16),
        text(ext).size(12).color(rgb(MUTED))
    ]
    .spacing(5);
    let content = row![icons::format(format.extension, format.color, 37), labels]
        .spacing(16)
        .align_y(Alignment::Center);
    button(container(content).center_y(Length::Fill))
        .padding([12, 18])
        .width(Length::Fill)
        .height(88)
        .style(|_, status| tile_style(status))
        .on_press(Message::Create(index))
        .into()
}

fn project_tile(
    title: &'static str,
    detail: &'static str,
    icon: &'static str,
    message: Message,
) -> Element<'static, Message> {
    let symbol = container(icons::navigation(icon, 28))
        .padding(12)
        .style(|_| container::Style {
            border: Border {
                radius: 8.0.into(),
                ..Default::default()
            },
            ..surface(0x303846)
        });
    let content = row![
        symbol,
        column![
            text(title).size(17),
            text(detail).size(13).color(rgb(MUTED))
        ]
        .spacing(6)
    ]
    .spacing(16)
    .align_y(Alignment::Center);
    button(container(content).center_y(Length::Fill))
        .padding([14, 18])
        .width(Length::Fill)
        .height(100)
        .style(|_, status| tile_style(status))
        .on_press(message)
        .into()
}

fn toggle(label: &str, message: Message) -> Element<'static, Message> {
    button(text(label.to_owned()).size(13).color(rgb(ACCENT)))
        .padding([8, 12])
        .style(|_, status| button::Style {
            background: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                Some(Background::Color(rgb(HOVER)))
            } else {
                None
            },
            text_color: rgb(ACCENT),
            border: Border {
                radius: 5.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(message)
        .into()
}

impl Workspace {
    pub(super) fn home_view(&self) -> Element<'_, Message> {
        let brand = row![icons::navigation("brand", 35), text("Websmith").size(25)]
            .spacing(10)
            .align_y(Alignment::Center);
        let mut sidebar = column![
            container(brand).padding([6, 4]),
            Space::with_height(25),
            nav("New file", "new", true, Message::Home),
            nav("Open file", "open", false, Message::Open),
            Space::with_height(12),
            nav("Open project", "folder", false, Message::OpenProject),
            Space::with_height(Length::Fill)
        ]
        .spacing(4);
        if !self.documents.is_empty() {
            sidebar = sidebar.push(nav("Return to editor", "editor", false, Message::Resume));
        }
        let sidebar = container(sidebar)
            .padding([22, 16])
            .width(228)
            .height(Length::Fill)
            .style(|_| surface(SIDEBAR));

        let search = row![
            icons::navigation("search", 17),
            text_input("Search formats", &self.query)
                .on_input(Message::Search)
                .size(14)
                .padding([9, 3])
                .style(|_, _| text_input::Style {
                    background: Background::Color(rgb(TILE)),
                    border: Border::default(),
                    icon: rgb(MUTED),
                    placeholder: rgb(MUTED),
                    value: rgb(TEXT),
                    selection: rgb(0x3b5275),
                })
        ]
        .align_y(Alignment::Center)
        .spacing(5);
        let search = container(search)
            .width(260)
            .padding([0, 10])
            .style(|_| container::Style {
                border: Border {
                    color: rgb(EDGE),
                    width: 1.0,
                    radius: 7.0.into(),
                },
                ..surface(TILE)
            });
        let heading = row![
            text("New file").size(30),
            Space::with_width(Length::Fill),
            search
        ]
        .align_y(Alignment::Center);
        let chooser = if self.all_formats {
            toggle("Show popular", Message::Home)
        } else {
            toggle("All formats", Message::New)
        };
        let subheading = row![
            text(if self.query.trim().is_empty() {
                if self.all_formats {
                    "All formats"
                } else {
                    "Popular formats"
                }
            } else {
                "Search results"
            })
            .size(16)
            .color(rgb(TEXT)),
            Space::with_width(Length::Fill),
            chooser
        ]
        .align_y(Alignment::Center);
        let mut body = column![heading, Space::with_height(4), subheading].spacing(12);
        let visible: Vec<_> = FORMATS
            .iter()
            .enumerate()
            .filter(|(index, format)| {
                if self.all_formats || !self.query.trim().is_empty() {
                    formats::matches(format, &self.query)
                } else {
                    *index < formats::POPULAR
                }
            })
            .collect();

        for chunk in visible.chunks(3) {
            let mut tiles = row![].spacing(12);
            for &(index, format) in chunk {
                tiles = tiles.push(format_tile(index, format));
            }
            for _ in chunk.len()..3 {
                tiles = tiles.push(Space::with_width(Length::Fill));
            }
            body = body.push(tiles);
        }
        if visible.is_empty() {
            body = body.push(text("No matching formats").size(14).color(rgb(MUTED)));
        }

        if !self.all_formats && self.query.trim().is_empty() {
            body = body.push(Space::with_height(16));
            body = body.push(text("New project").size(20));
            body = body.push(
                row![
                    project_tile(
                        "Static website",
                        "HTML, CSS and JavaScript",
                        "website",
                        Message::NewProject(true)
                    ),
                    project_tile(
                        "Empty project",
                        "Choose a folder",
                        "project",
                        Message::NewProject(false)
                    )
                ]
                .spacing(12),
            );
        }

        if self.project.is_some() {
            body = body.push(Space::with_height(12));
            body = body.push(text("Current project").size(19));
            body = body.push(self.project_browser());
        }
        if !self.recent.is_empty() {
            body = body.push(Space::with_height(12));
            body = body.push(text("Recent projects").size(19));
            for project in &self.recent {
                let content = row![
                    icons::navigation("folder", 23),
                    column![
                        text(crate::filename(project)).size(15),
                        text(project.display().to_string())
                            .size(12)
                            .color(rgb(MUTED))
                    ]
                    .spacing(4),
                    Space::with_width(Length::Fill)
                ]
                .spacing(12)
                .align_y(Alignment::Center);
                body = body.push(
                    button(content)
                        .width(Length::Fill)
                        .padding([12, 16])
                        .style(|_, status| tile_style(status))
                        .on_press(Message::Recent(project.clone())),
                );
            }
        }
        if !matches!(
            self.status.as_str(),
            "Ready" | "New document" | "Document opened" | "Saved" | "Project opened"
        ) {
            body = body.push(
                container(text(&self.status).size(13).color(rgb(TEXT)))
                    .padding(12)
                    .width(Length::Fill)
                    .style(|_| surface(CHROME)),
            );
        }
        let body =
            scrollable(container(body).padding([32, 36]).width(Length::Fill)).height(Length::Fill);
        container(row![sidebar, body].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| surface(CANVAS))
            .into()
    }
}
