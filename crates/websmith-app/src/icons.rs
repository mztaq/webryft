//! Embedded vector icons, shared by all desktop views.

use crate::{Message, rgb};
use iced::widget::svg;
use iced::{Element, Length};

macro_rules! brand {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/icons/devicon/", $name, ".svg"))
    };
}

macro_rules! glyph {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/icons/websmith/", $name, ".svg"))
    };
}

fn icon(
    bytes: &'static [u8],
    size: u16,
    tint: Option<u32>,
) -> Element<'static, Message> {
    svg::Svg::new(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(f32::from(size)))
        .height(Length::Fixed(f32::from(size)))
        .style(move |_, _| svg::Style {
            color: tint.map(rgb),
        })
        .into()
}

pub fn format(extension: &str, color: u32, size: u16) -> Element<'static, Message> {
    let (bytes, tint): (&'static [u8], Option<u32>) = match extension {
        "html" | "htm" | "xhtml" => (brand!("html"), None),
        "css" => (brand!("css"), None),
        "js" => (brand!("js"), None),
        "ts" => (brand!("ts"), None),
        "php" => (brand!("php"), None),
        "scss" | "sass" => (brand!("sass"), None),
        "less" => (brand!("less"), None),
        "jsx" | "tsx" => (brand!("react"), None),
        "py" => (brand!("python"), None),
        "rb" => (brand!("ruby"), None),
        "vue" => (brand!("vue"), None),
        "svelte" => (brand!("svelte"), None),
        "astro" => (brand!("astro"), None),
        "gitignore" => (brand!("git"), None),
        "rs" => (brand!("rust"), Some(0xe8ebf2)),
        "go" => (brand!("go"), None),
        "java" | "jsp" => (brand!("java"), None),
        "cs" | "aspx" => (brand!("csharp"), None),
        "Dockerfile" => (brand!("docker"), None),
        "hbs" => (brand!("handlebars"), None),
        "svg" => (glyph!("vector"), Some(color)),
        "json" | "webmanifest" => (glyph!("braces"), Some(color)),
        "xml" | "twig" | "ejs" | "liquid" | "wat" => (glyph!("code"), Some(color)),
        "md" => (glyph!("markdown"), Some(color)),
        "csv" => (glyph!("table"), Some(color)),
        "sql" => (glyph!("database"), Some(color)),
        "env" | "ini" | "yaml" | "toml" => (glyph!("settings"), Some(color)),
        "sh" => (glyph!("terminal"), Some(color)),
        _ => (glyph!("file"), Some(color)),
    };
    icon(bytes, size, tint)
}

pub fn navigation(name: &str, size: u16) -> Element<'static, Message> {
    let bytes: &'static [u8] = match name {
        "brand" => glyph!("brand"),
        "new" => glyph!("newfile"),
        "open" => glyph!("open"),
        "folder" => glyph!("folder"),
        "website" => glyph!("globe"),
        "project" => glyph!("folderplus"),
        "editor" => glyph!("editor"),
        "search" => glyph!("search"),
        _ => glyph!("file"),
    };
    icon(bytes, size, None)
}
