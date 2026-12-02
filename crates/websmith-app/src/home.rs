//! Welcome screen and file type picker.

use super::*;
use iced::widget::text_input;

fn format_tile(index: usize, format: &formats::Format) -> Element<'static, Message> {
    let icon = container(
        text(format.badge)
            .font(Font::MONOSPACE)
            .size(13)
            .color(rgb(format.color)),
    )
    .padding(8)
    .style(|_| container::Style {
        border: Border {
            radius: 5.0.into(),
            ..Default::default()
        },
        ..surface(0x30353d)
    });
    let labels = column![
        text(format.name).size(15),
        text(format.extension).size(12).color(rgb(MUTED))
    ]
    .spacing(4);
    let content = column![icon, labels].spacing(12);
    button(content)
        .padding(16)
        .width(Length::Fill)
        .height(112)
        .style(|_, status| button::Style {
            background: Some(Background::Color(rgb(
                if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    0x303843
                } else {
                    0x252930
                },
            ))),
            text_color: rgb(TEXT),
            border: Border {
                color: rgb(0x3b424c),
                width: 1.0,
                radius: 7.0.into(),
            },
            ..Default::default()
        })
        .on_press(Message::Create(index))
        .into()
}

impl Workspace {
    pub(super) fn home_view(&self) -> Element<'_, Message> {
        let mut sidebar = column![
            text("Websmith").size(28),
            Space::with_height(20),
            control("Home", !self.all_formats, Some(Message::Home)).width(Length::Fill),
            control("New file", self.all_formats, Some(Message::New)).width(Length::Fill),
            control("Open file", false, Some(Message::Open)).width(Length::Fill),
            control("New website", false, Some(Message::NewProject(true))).width(Length::Fill),
            control("New empty project", false, Some(Message::NewProject(false)))
                .width(Length::Fill),
            control("Open project", false, Some(Message::OpenProject)).width(Length::Fill)
        ]
        .spacing(8);
        if !self.documents.is_empty() {
            sidebar = sidebar.push(control("Return to editor", false, Some(Message::Resume)));
        }
        sidebar = sidebar
            .push(Space::with_height(Length::Fill))
            .push(text("Development preview").size(12).color(rgb(MUTED)));
        let sidebar = container(sidebar)
            .padding(24)
            .width(235)
            .height(Length::Fill)
            .style(|_| surface(CHROME));

        let mut body = column![
            text("Create a new file").size(28),
            text_input("Search file types...", &self.query)
                .on_input(Message::Search)
                .padding(10)
                .width(Length::Fill)
        ]
        .spacing(18);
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
            body = body.push(hint("No matching file types."));
        }
        if !self.all_formats && self.query.trim().is_empty() {
            body = body.push(control("Browse all file types", false, Some(Message::New)));
        }
        body = body.push(horizontal_line());
        if self.project.is_some() {
            body = body.push(text("Current project").size(19));
            body = body.push(self.project_browser());
            body = body.push(horizontal_line());
        }
        body = body.push(text("Recent projects").size(19));
        if self.recent.is_empty() {
            body = body.push(hint("Your opened projects will appear here."));
        }
        for project in &self.recent {
            let item = control(
                project.display().to_string(),
                false,
                Some(Message::Recent(project.clone())),
            );
            body = body.push(item.width(Length::Fill));
        }
        let body = scrollable(container(body).padding(30).width(Length::Fill))
            .height(Length::Fill);
        let status = container(text(&self.status).size(12).color(rgb(MUTED)))
            .padding([5, 10])
            .width(Length::Fill)
            .style(|_| surface(CHROME));
        let root = column![
            row![sidebar, body].height(Length::Fill),
            horizontal_line(),
            status
        ];
        container(root)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| surface(CANVAS))
            .into()
    }
}
