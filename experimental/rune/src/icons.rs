//! Locally embedded Devicon (MIT), Lucide (ISC/MIT) and original Webryft artwork.
use rune::{Color, Icon, color::hex};
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

pub fn format(extension: &str, color: u32) -> (&'static Icon, Color) {
    let mark = match extension {
        "html" | "htm" | "xhtml" => &HTML,
        "css" => &CSS,
        "js" => &JS,
        "ts" => &TS,
        "jsx" | "tsx" => &REACT,
        "php" => &PHP,
        "json" | "webmanifest" => &JSON,
        "md" => &MARKDOWN,
        "scss" | "sass" => &SASS,
        "less" => &LESS,
        "py" => &PYTHON,
        "rb" => &RUBY,
        "vue" => &VUE,
        "svelte" => &SVELTE,
        "astro" => &ASTRO,
        "gitignore" => &GIT,
        "hbs" => &HANDLEBARS,
        "rs" => &RUST,
        "go" => &GO,
        "java" | "jsp" => &JAVA,
        "cs" | "aspx" => &CSHARP,
        "Dockerfile" => &DOCKER,
        _ => &CODE,
    };
    (mark, hex(&format!("#{color:06x}")).expect("format color"))
}

pub fn for_filename(name: &str) -> (&'static Icon, Color) {
    websmith_ui::formats::for_filename(name)
        .map_or((&FILE, hex("#758093").expect("file icon color")), |f| {
            format(f.extension, f.color)
        })
}
