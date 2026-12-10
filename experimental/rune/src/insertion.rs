//! Parameterised insertion. The modal retains a source/selection fence and emits
//! ordinary HTML through the same source undo transaction as canvas editing.
use crate::{preview::Mode, state::State};
use rune::{TextEdit, Tx};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Table,
    Link,
    Email,
    Unordered,
    Ordered,
    Image,
    Video,
    Audio,
    Form,
    Input,
    Button,
}

impl Kind {
    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "table" => Self::Table,
            "link" => Self::Link,
            "email" => Self::Email,
            "unordered" => Self::Unordered,
            "ordered" => Self::Ordered,
            "image" => Self::Image,
            "video" => Self::Video,
            "audio" => Self::Audio,
            "form" => Self::Form,
            "input" => Self::Input,
            "button" => Self::Button,
            _ => return None,
        })
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Table => "Insert table",
            Self::Link => "Insert hyperlink",
            Self::Email => "Insert email link",
            Self::Unordered | Self::Ordered => "Insert list",
            Self::Image => "Insert image",
            Self::Video => "Insert video",
            Self::Audio => "Insert audio",
            Self::Form => "Insert form",
            Self::Input => "Insert text field",
            Self::Button => "Insert button",
        }
    }
}

struct Target {
    document: u64,
    source: String,
    selected: Option<usize>,
    mode: Mode,
    anchor: usize,
    focus: usize,
}

#[derive(Default)]
pub struct InsertDialog {
    target: Option<Target>,
    pub kind: Kind,
    pub first: TextEdit,
    pub second: TextEdit,
    pub third: TextEdit,
    pub header_row: bool,
    pub header_column: bool,
    pub option: bool,
    pub error: Option<String>,
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn url(value: &str, empty: bool) -> Result<String, String> {
    let value = value.trim();
    if value.is_empty() && !empty {
        return Err("Enter a destination.".into());
    }
    if value.chars().any(char::is_control) || value.len() > 4096 {
        return Err("Enter a valid relative path or URL.".into());
    }
    // Allow ordinary project paths/fragments and explicit web/mail protocols.
    // Script, data and file protocols are never emitted by these forms.
    if let Some((scheme, _)) = value.split_once(':')
        && !scheme.contains(['/', '#', '?'])
        && !matches!(
            scheme.to_ascii_lowercase().as_str(),
            "http" | "https" | "mailto" | "tel"
        )
    {
        return Err("Use a relative path, https, http, mailto or tel destination.".into());
    }
    Ok(escape(value))
}

impl InsertDialog {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }
    pub fn cancel(&mut self) {
        self.target = None;
        self.error = None;
    }

    pub fn dimensions(&self) -> Result<(usize, usize), String> {
        let rows = self.first.text.trim().parse::<usize>().unwrap_or(0);
        let cols = self.second.text.trim().parse::<usize>().unwrap_or(0);
        if !(1..=100).contains(&rows) || !(1..=30).contains(&cols) || rows * cols > 2000 {
            return Err("Use 1–100 rows, 1–30 columns and at most 2,000 cells.".into());
        }
        Ok((rows, cols))
    }

    pub fn markup(&self) -> Result<String, String> {
        let first = escape(self.first.text.trim());
        let second = escape(self.second.text.trim());
        match self.kind {
            Kind::Table => {
                let (rows, cols) = self.dimensions()?;
                let mut html = String::from("<table>\n");
                let caption = self.third.text.trim();
                if !caption.is_empty() {
                    html.push_str(&format!("    <caption>{}</caption>\n", escape(caption)));
                }
                for r in 0..rows {
                    if r == 0 && self.header_row {
                        html.push_str("    <thead>\n");
                    }
                    if r == usize::from(self.header_row) {
                        html.push_str("    <tbody>\n");
                    }
                    html.push_str("        <tr>\n");
                    for c in 0..cols {
                        let cell = if self.header_row && r == 0 {
                            format!("<th scope=\"col\">Heading {}</th>", c + 1)
                        } else if self.header_column && c == 0 {
                            format!(
                                "<th scope=\"row\">Row {}</th>",
                                r + 1 - usize::from(self.header_row)
                            )
                        } else {
                            "<td></td>".into()
                        };
                        html.push_str(&format!("            {cell}\n"));
                    }
                    html.push_str("        </tr>\n");
                    if r == 0 && self.header_row {
                        html.push_str("    </thead>\n");
                    }
                }
                if rows > usize::from(self.header_row) {
                    html.push_str("    </tbody>\n");
                }
                html.push_str("</table>");
                Ok(html)
            }
            Kind::Link | Kind::Email => {
                if first.is_empty() {
                    return Err("Enter the link text.".into());
                }
                let destination = if self.kind == Kind::Email {
                    let address = self.second.text.trim();
                    if !address.contains('@') || address.contains([' ', '?', '#', ':']) {
                        return Err("Enter an email address.".into());
                    }
                    url(&format!("mailto:{address}"), false)?
                } else {
                    url(&self.second.text, false)?
                };
                let target = if self.option {
                    " target=\"_blank\" rel=\"noopener noreferrer\""
                } else {
                    ""
                };
                Ok(format!("<a href=\"{destination}\"{target}>{first}</a>"))
            }
            Kind::Ordered | Kind::Unordered => {
                let items: Vec<_> = self
                    .first
                    .text
                    .lines()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect();
                if items.is_empty() || items.len() > 100 {
                    return Err("Enter 1–100 items, one per line.".into());
                }
                let tag = if self.kind == Kind::Ordered {
                    "ol"
                } else {
                    "ul"
                };
                let items = items
                    .iter()
                    .map(|s| format!("    <li>{}</li>", escape(s)))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(format!("<{tag}>\n{items}\n</{tag}>"))
            }
            Kind::Image => {
                if first.is_empty() && !self.option {
                    return Err("Add alternative text, or mark the image as decorative.".into());
                }
                let alt = if self.option { "" } else { &first };
                Ok(format!(
                    "<img src=\"{}\" alt=\"{alt}\">",
                    url(&self.second.text, false)?
                ))
            }
            Kind::Video | Kind::Audio => {
                let tag = if self.kind == Kind::Video {
                    "video"
                } else {
                    "audio"
                };
                Ok(format!(
                    "<{tag} src=\"{}\" controls></{tag}>",
                    url(&self.second.text, false)?
                ))
            }
            Kind::Input => {
                if first.is_empty() || second.is_empty() {
                    return Err("Enter a label and field name.".into());
                }
                Ok(format!(
                    "<label>{first} <input name=\"{second}\" type=\"text\"{}></label>",
                    if self.option { " required" } else { "" }
                ))
            }
            Kind::Button => {
                if first.is_empty() {
                    return Err("Enter button text.".into());
                }
                Ok(format!(
                    "<button type=\"{}\">{first}</button>",
                    if self.option { "submit" } else { "button" }
                ))
            }
            Kind::Form => Ok(format!(
                "<form action=\"{}\" method=\"{}\">\n    <button type=\"submit\">Submit</button>\n</form>",
                url(&self.first.text, true)?,
                if self.option { "post" } else { "get" }
            )),
        }
    }
}

impl State {
    pub fn begin_insert(&mut self, kind: Kind, media: Option<&str>, tx: &mut Tx) {
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let (first, second, third) = match kind {
            Kind::Table => ("3", "3", ""),
            Kind::Link => ("", "", ""),
            Kind::Email => ("", "", ""),
            Kind::Ordered | Kind::Unordered => ("", "", ""),
            Kind::Image | Kind::Video | Kind::Audio => ("", media.unwrap_or(""), ""),
            Kind::Input => ("", "", ""),
            Kind::Button => ("Button", "", ""),
            Kind::Form => ("", "", ""),
        };
        self.insertion = InsertDialog {
            target: Some(Target {
                document: doc.id,
                source: doc.edit.text.clone(),
                selected: self.preview.selected,
                mode: self.preview.mode,
                anchor: doc.edit.anchor,
                focus: doc.edit.focus,
            }),
            kind,
            first: TextEdit::new(first),
            second: TextEdit::new(second),
            third: TextEdit::new(third),
            header_row: true,
            ..Default::default()
        };
        self.preview_visibility();
        tx.focus(
            if matches!(kind, Kind::Video | Kind::Audio) {
                "insert-second"
            } else {
                "insert-first"
            },
            false,
        );
    }

    pub fn confirm_insert(&mut self, tx: &mut Tx) {
        let Some(target) = &self.insertion.target else {
            return;
        };
        if self.home
            || self.docs.get(self.active).is_none_or(|d| {
                d.id != target.document
                    || d.edit.text != target.source
                    || (target.mode == Mode::Code
                        && (d.edit.anchor != target.anchor || d.edit.focus != target.focus))
            })
            || self.preview.selected != target.selected
            || self.preview.mode != target.mode
        {
            self.insertion.error =
                Some("Document or selection changed. Cancel and insert again.".into());
            return;
        }
        match self.insertion.markup() {
            Ok(markup) => {
                self.insertion.cancel();
                self.insert_markup(&markup, tx);
                if self.preview.mode == Mode::Code {
                    tx.focus(format!("source-{}", self.docs[self.active].id), false);
                }
            }
            Err(error) => self.insertion.error = Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(kind: Kind, first: &str, second: &str) -> InsertDialog {
        InsertDialog {
            kind,
            first: TextEdit::new(first),
            second: TextEdit::new(second),
            ..Default::default()
        }
    }

    #[test]
    fn tables_bound_work_and_balance_header_sections() {
        for (rows, cols) in [
            ("0", "1"),
            ("-1", "3"),
            ("1", "31"),
            ("101", "1"),
            ("100", "30"),
            ("2x", "2"),
        ] {
            assert!(draft(Kind::Table, rows, cols).markup().is_err());
        }
        let mut table = draft(Kind::Table, "1", "1");
        table.header_row = true;
        let html = table.markup().unwrap();
        assert!(html.contains("<thead>"));
        assert!(!html.contains("<tbody>"));
        table.header_row = false;
        let html = table.markup().unwrap();
        assert!(!html.contains("<thead>"));
        assert!(html.contains("<tbody>"));
        assert!(html.contains("</tbody>"));
        assert_eq!(
            draft(Kind::Table, "100", "20")
                .markup()
                .unwrap()
                .matches("<td>")
                .count(),
            2000
        );
    }

    #[test]
    fn link_list_and_image_forms_escape_content_and_reject_script_destinations() {
        let mut link = draft(Kind::Link, "About <us> & coast", "pages/about.html?x=1&y=2");
        link.option = true;
        let html = link.markup().unwrap();
        assert!(html.contains("About &lt;us&gt; &amp; coast"));
        assert!(html.contains("?x=1&amp;y=2"));
        assert!(html.contains("rel=\"noopener noreferrer\""));
        for destination in [
            "javascript:alert(1)",
            "data:text/html,x",
            "JaVaScRiPt:foo",
            "java\nscript:foo",
            "file:///private",
        ] {
            assert!(draft(Kind::Link, "Click", destination).markup().is_err());
        }
        assert_eq!(
            draft(Kind::Ordered, "Coast & tides\n\n<birds>", "")
                .markup()
                .unwrap(),
            "<ol>\n    <li>Coast &amp; tides</li>\n    <li>&lt;birds&gt;</li>\n</ol>"
        );
        let mut image = draft(Kind::Image, "", "images/coast.png");
        assert!(image.markup().is_err());
        image.option = true;
        assert!(image.markup().unwrap().contains("alt=\"\""));
        image.option = false;
        image.first = TextEdit::new("Coastal \"view\"");
        assert!(
            image
                .markup()
                .unwrap()
                .contains("alt=\"Coastal &quot;view&quot;\"")
        );
    }
}
