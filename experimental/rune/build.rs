//! Embed the local SVG catalogue without runtime file or network access.
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../assets/icons");
    let mut generated = String::new();
    for (name, file, outline) in [
        ("BRAND", "webryft/brand.svg", false),
        ("CODE", "lucide/code-xml.svg", true),
        ("DESIGN", "lucide/mouse-pointer-2.svg", true),
        ("SPLIT", "lucide/columns-2.svg", true),
        ("LIVE", "lucide/globe.svg", true),
        ("SEARCH", "lucide/search.svg", true),
        ("SUN", "lucide/sun.svg", true),
        ("HOME", "lucide/house.svg", true),
        ("FILE", "lucide/file.svg", true),
        ("FOLDER", "lucide/folder.svg", true),
        ("REFRESH", "lucide/refresh-cw.svg", true),
        ("UP", "lucide/arrow-up.svg", true),
        ("ARROW", "lucide/arrow-right.svg", true),
        ("CLOCK", "lucide/clock-3.svg", true),
        ("CLOSE", "lucide/x.svg", true),
        ("PLUS", "lucide/plus.svg", true),
        ("SAVE", "lucide/save.svg", true),
        ("PANEL", "lucide/panel-left.svg", true),
        ("HEADING", "lucide/heading-1.svg", true),
        ("TEXT", "lucide/pilcrow.svg", true),
        ("LINK", "lucide/link.svg", true),
        ("MAIL", "lucide/mail.svg", true),
        ("LIST", "lucide/list.svg", true),
        ("LIST_ORDERED", "lucide/list-ordered.svg", true),
        ("IMAGE", "lucide/image.svg", true),
        ("VIDEO", "lucide/video.svg", true),
        ("AUDIO", "lucide/volume-2.svg", true),
        ("TABLE", "lucide/table.svg", true),
        ("LAYOUT", "lucide/panels-top-left.svg", true),
        ("MINUS", "lucide/minus.svg", true),
        ("CORNER", "lucide/corner-down-left.svg", true),
        ("FORM", "lucide/text-cursor-input.svg", true),
        ("RECTANGLE", "lucide/rectangle-horizontal.svg", true),
        ("CHECK", "lucide/check.svg", true),
        ("STYLE", "lucide/sliders-horizontal.svg", true),
        ("COPY", "lucide/copy.svg", true),
        ("TRASH", "lucide/trash.svg", true),
        ("FORMAT", "lucide/braces.svg", true),
        ("HTML", "devicon/html.svg", false),
        ("CSS", "devicon/css.svg", false),
        ("JS", "devicon/js.svg", false),
        ("TS", "devicon/ts.svg", false),
        ("PHP", "devicon/php.svg", false),
        ("JSON", "devicon/json.svg", false),
        ("MARKDOWN", "devicon/markdown.svg", false),
        ("SASS", "devicon/sass.svg", false),
        ("LESS", "devicon/less.svg", false),
        ("REACT", "devicon/react.svg", false),
        ("PYTHON", "devicon/python.svg", false),
        ("RUBY", "devicon/ruby.svg", false),
        ("VUE", "devicon/vue.svg", false),
        ("SVELTE", "devicon/svelte.svg", false),
        ("ASTRO", "devicon/astro.svg", false),
        ("GIT", "devicon/git.svg", false),
        ("HANDLEBARS", "devicon/handlebars.svg", false),
        ("RUST", "devicon/rust.svg", false),
        ("GO", "devicon/go.svg", false),
        ("JAVA", "devicon/java.svg", false),
        ("CSHARP", "devicon/csharp.svg", false),
        ("DOCKER", "devicon/docker.svg", false),
    ] {
        let path = root.join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        let svg = fs::read_to_string(&path).expect("embedded SVG asset");
        let start = svg.find("<svg").expect("SVG root");
        let head_end = start + svg[start..].find('>').expect("SVG header");
        let head = &svg[start..head_end];
        let view: f32 = head
            .split("viewBox=\"")
            .nth(1)
            .and_then(|v| v.split('"').next())
            .and_then(|v| v.split_whitespace().nth(2))
            .unwrap_or("24")
            .parse()
            .expect("SVG viewBox width");
        let content = &svg[head_end + 1..svg.rfind("</svg>").expect("SVG closing tag")];
        let body = if outline {
            format!(
                "<g fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{content}</g>"
            )
        } else {
            content.into()
        };
        generated.push_str(&format!("pub static {name}: rune::Icon = rune::Icon {{ name: {:?}, view: {view:?}, body: {body:?} }};\n", format!("webryft-{}", name.to_lowercase())));
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icons.rs"),
        generated,
    )
    .unwrap();
}
