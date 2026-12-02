//! Source document types. Runtime support is independent of source editing.

pub struct Format {
    pub name: &'static str,
    pub extension: &'static str,
    pub category: &'static str,
    pub badge: &'static str,
    pub syntax: &'static str,
    pub color: u32,
    pub starter: &'static str,
}

pub const POPULAR: usize = 9;

pub const FORMATS: &[Format] = &[
    Format {
        name: "HTML",
        extension: "html",
        category: "Web pages",
        badge: "HTML",
        syntax: "html",
        color: 0xe58b67,
        starter: "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <meta charset=\"UTF-8\">\n    <title>Untitled</title>\n</head>\n<body>\n\n</body>\n</html>\n",
    },
    Format {
        name: "CSS",
        extension: "css",
        category: "Styling",
        badge: "CSS",
        syntax: "css",
        color: 0x83aaf0,
        starter: "/* Stylesheet */\n",
    },
    Format {
        name: "JavaScript",
        extension: "js",
        category: "Scripting",
        badge: "JS",
        syntax: "js",
        color: 0xe5cc75,
        starter: "",
    },
    Format {
        name: "TypeScript",
        extension: "ts",
        category: "Scripting",
        badge: "TS",
        syntax: "ts",
        color: 0x83aaf0,
        starter: "",
    },
    Format {
        name: "PHP",
        extension: "php",
        category: "Server-side",
        badge: "PHP",
        syntax: "php",
        color: 0xb09ce2,
        starter: "<?php\n",
    },
    Format {
        name: "SVG",
        extension: "svg",
        category: "Graphics",
        badge: "SVG",
        syntax: "xml",
        color: 0xe5b176,
        starter: "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\">\n</svg>\n",
    },
    Format {
        name: "JSON",
        extension: "json",
        category: "Data",
        badge: "JSON",
        syntax: "json",
        color: 0xa9ca86,
        starter: "{\n}\n",
    },
    Format {
        name: "XML",
        extension: "xml",
        category: "Data",
        badge: "XML",
        syntax: "xml",
        color: 0xe5a176,
        starter: "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    },
    Format {
        name: "Markdown",
        extension: "md",
        category: "Documentation",
        badge: "MD",
        syntax: "md",
        color: 0xa0b7d5,
        starter: "# Untitled\n",
    },
    Format {
        name: "HTML (legacy)",
        extension: "htm",
        category: "Web pages",
        badge: "HTM",
        syntax: "html",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "XHTML",
        extension: "xhtml",
        category: "Web pages",
        badge: "XHT",
        syntax: "html",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "SCSS",
        extension: "scss",
        category: "Styling",
        badge: "SCSS",
        syntax: "scss",
        color: 0xdd9ac2,
        starter: "",
    },
    Format {
        name: "Sass",
        extension: "sass",
        category: "Styling",
        badge: "SASS",
        syntax: "sass",
        color: 0xdd9ac2,
        starter: "",
    },
    Format {
        name: "Less",
        extension: "less",
        category: "Styling",
        badge: "LESS",
        syntax: "less",
        color: 0x83aaf0,
        starter: "",
    },
    Format {
        name: "JSX",
        extension: "jsx",
        category: "Scripting",
        badge: "JSX",
        syntax: "js",
        color: 0x83c9e4,
        starter: "",
    },
    Format {
        name: "TSX",
        extension: "tsx",
        category: "Scripting",
        badge: "TSX",
        syntax: "ts",
        color: 0x83c9e4,
        starter: "",
    },
    Format {
        name: "ASP.NET",
        extension: "aspx",
        category: "Server-side",
        badge: "ASP",
        syntax: "html",
        color: 0xb09ce2,
        starter: "",
    },
    Format {
        name: "JSP",
        extension: "jsp",
        category: "Server-side",
        badge: "JSP",
        syntax: "html",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "Python",
        extension: "py",
        category: "Server-side",
        badge: "PY",
        syntax: "py",
        color: 0xe5cc75,
        starter: "",
    },
    Format {
        name: "Ruby",
        extension: "rb",
        category: "Server-side",
        badge: "RB",
        syntax: "rb",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "Vue",
        extension: "vue",
        category: "Frameworks",
        badge: "VUE",
        syntax: "html",
        color: 0x85cbb0,
        starter: "<template>\n</template>\n",
    },
    Format {
        name: "Svelte",
        extension: "svelte",
        category: "Frameworks",
        badge: "SV",
        syntax: "html",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "Astro",
        extension: "astro",
        category: "Frameworks",
        badge: "AST",
        syntax: "html",
        color: 0xb09ce2,
        starter: "---\n---\n",
    },
    Format {
        name: "YAML",
        extension: "yaml",
        category: "Data",
        badge: "YML",
        syntax: "yaml",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "TOML",
        extension: "toml",
        category: "Data",
        badge: "TOML",
        syntax: "toml",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "CSV",
        extension: "csv",
        category: "Data",
        badge: "CSV",
        syntax: "txt",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "Plain text",
        extension: "txt",
        category: "Documentation",
        badge: "TXT",
        syntax: "txt",
        color: 0xa0b7d5,
        starter: "",
    },
    Format {
        name: "SQL",
        extension: "sql",
        category: "Database",
        badge: "SQL",
        syntax: "sql",
        color: 0x83c9e4,
        starter: "",
    },
    Format {
        name: "Environment",
        extension: "env",
        category: "Configuration",
        badge: "ENV",
        syntax: "txt",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "INI",
        extension: "ini",
        category: "Configuration",
        badge: "INI",
        syntax: "ini",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "Web manifest",
        extension: "webmanifest",
        category: "Configuration",
        badge: "WEB",
        syntax: "json",
        color: 0xa9ca86,
        starter: "{\n}\n",
    },
    Format {
        name: "Git ignore",
        extension: "gitignore",
        category: "Configuration",
        badge: "GIT",
        syntax: "txt",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "Handlebars",
        extension: "hbs",
        category: "Templates",
        badge: "HBS",
        syntax: "html",
        color: 0xe5b176,
        starter: "",
    },
    Format {
        name: "Twig",
        extension: "twig",
        category: "Templates",
        badge: "TWIG",
        syntax: "html",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "EJS",
        extension: "ejs",
        category: "Templates",
        badge: "EJS",
        syntax: "html",
        color: 0xe5cc75,
        starter: "",
    },
    Format {
        name: "Liquid",
        extension: "liquid",
        category: "Templates",
        badge: "LIQ",
        syntax: "html",
        color: 0x83c9e4,
        starter: "",
    },
    Format {
        name: "Rust",
        extension: "rs",
        category: "Server-side",
        badge: "RS",
        syntax: "rs",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "Go",
        extension: "go",
        category: "Server-side",
        badge: "GO",
        syntax: "go",
        color: 0x83c9e4,
        starter: "",
    },
    Format {
        name: "Java",
        extension: "java",
        category: "Server-side",
        badge: "JAVA",
        syntax: "java",
        color: 0xe58b67,
        starter: "",
    },
    Format {
        name: "C#",
        extension: "cs",
        category: "Server-side",
        badge: "CS",
        syntax: "cs",
        color: 0xb09ce2,
        starter: "",
    },
    Format {
        name: "Shell",
        extension: "sh",
        category: "Configuration",
        badge: "SH",
        syntax: "sh",
        color: 0xa9ca86,
        starter: "",
    },
    Format {
        name: "Dockerfile",
        extension: "Dockerfile",
        category: "Configuration",
        badge: "DOCK",
        syntax: "txt",
        color: 0x83aaf0,
        starter: "",
    },
    Format {
        name: "WebAssembly text",
        extension: "wat",
        category: "Scripting",
        badge: "WAT",
        syntax: "txt",
        color: 0xb09ce2,
        starter: "",
    },
];

pub fn matches(format: &Format, query: &str) -> bool {
    let query = query.trim().trim_start_matches('.').to_lowercase();
    [format.name, format.extension, format.category]
        .iter()
        .any(|value| value.to_lowercase().contains(&query))
}

pub fn for_filename(filename: &str) -> Option<&'static Format> {
    let extension = filename.rsplit('.').next().unwrap_or(filename);
    FORMATS
        .iter()
        .find(|format| format.extension.eq_ignore_ascii_case(extension))
}

pub fn untitled(format: &Format, index: usize) -> String {
    match format.extension {
        "env" | "gitignore" => format!(".{}", format.extension),
        "Dockerfile" => "Dockerfile".into(),
        extension => format!("Untitled-{index}.{extension}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_names_and_extensions() {
        assert_eq!(for_filename("index.HTML").unwrap().name, "HTML");
        assert_eq!(for_filename(".gitignore").unwrap().name, "Git ignore");
        assert_eq!(for_filename("Dockerfile").unwrap().name, "Dockerfile");
        assert!(matches(&FORMATS[1], "styling"));
        assert!(matches(&FORMATS[1], ".css"));
        assert_eq!(untitled(&FORMATS[0], 3), "Untitled-3.html");
    }

    #[test]
    fn extensions_are_unique() {
        for (index, format) in FORMATS.iter().enumerate() {
            assert!(
                !FORMATS[..index]
                    .iter()
                    .any(|other| { other.extension.eq_ignore_ascii_case(format.extension) })
            );
        }
    }
}
