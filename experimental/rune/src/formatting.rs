//! Conservative offline formatting: HTML/CSS indentation and JSON pretty printing.
//! Text, raw elements, embedded languages and attribute spelling stay intact.
use crate::state::State;
use rune::Tx;
use websmith_core::text::{Snapshot, Text};

pub fn format(source: &str, language: &str) -> Result<String, String> {
    format_shared(source.into(), language)
}
fn format_shared(source: Text, language: &str) -> Result<String, String> {
    match language {
        "HTML" => {
            let html = websmith_html::Html::parse_shared(source.clone());
            let mut edits = Vec::new();
            let line_starts: Vec<_> = std::iter::once(0)
                .chain(memchr::memchr_iter(b'\n', source.as_bytes()).map(|i| i + 1))
                .collect();
            let mut levels: Vec<(usize, bool)> = Vec::with_capacity(html.elements.len());
            for node in &html.elements {
                let (depth, raw) = node.parent.map_or((0, false), |parent| {
                    let (depth, raw) = levels[parent];
                    (depth + 1, raw)
                });
                let raw_element =
                    matches!(node.tag.as_str(), "pre" | "textarea" | "script" | "style");
                levels.push((depth, raw || raw_element));
                if raw {
                    continue;
                }
                for offset in std::iter::once(node.opening.start).chain(
                    node.closing
                        .as_ref()
                        .filter(|_| !raw_element)
                        .map(|r| r.start),
                ) {
                    let start =
                        line_starts[line_starts.partition_point(|&start| start <= offset) - 1];
                    if source[start..offset]
                        .bytes()
                        .all(|b| matches!(b, b' ' | b'\t'))
                    {
                        edits.push((start..offset, "    ".repeat(depth.min(64))));
                    }
                }
            }
            edits.sort_by_key(|(range, _)| range.start);
            edits.dedup_by_key(|(range, _)| range.start);
            let mut out = String::with_capacity(source.len());
            let mut previous = 0;
            for (range, indentation) in edits {
                out.push_str(&source[previous..range.start]);
                out.push_str(&indentation);
                previous = range.end;
            }
            out.push_str(&source[previous..]);
            Ok(out)
        }
        "CSS" => Ok(css_indent(&source)),
        "JSON" => {
            let value: serde_json::Value =
                serde_json::from_str(&source).map_err(|e| e.to_string())?;
            let mut out = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
            if source.contains("\r\n") {
                out = out.replace('\n', "\r\n")
            }
            if source.ends_with('\n') {
                out.push_str(if source.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                })
            }
            Ok(out)
        }
        _ => Err("Formatting is available for HTML, CSS and JSON".into()),
    }
}

fn css_indent(source: &str) -> String {
    let mut depth = 0usize;
    let mut quote = 0;
    let mut escaped = false;
    let mut comment = false;
    let mut parens = 0usize;
    let mut out = String::with_capacity(source.len());
    for line in source.split_inclusive('\n') {
        let trimmed = line.trim_start_matches([' ', '\t']);
        if quote == 0 && !comment && parens == 0 && !trimmed.trim().is_empty() {
            out.push_str(
                &"    ".repeat(depth.saturating_sub(usize::from(trimmed.starts_with('}')))),
            );
            out.push_str(trimmed);
        } else {
            out.push_str(line)
        }
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            if escaped {
                escaped = false;
            } else if comment {
                if b == b'*' && bytes.get(i + 1) == Some(&b'/') {
                    comment = false;
                    i += 1;
                }
            } else if b == b'\\' {
                escaped = true;
            } else if quote != 0 {
                if b == quote {
                    quote = 0;
                }
            } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
                comment = true;
                i += 1;
            } else if matches!(b, b'\'' | b'"') {
                quote = b;
            } else if b == b'(' {
                parens += 1;
            } else if b == b')' {
                parens = parens.saturating_sub(1);
            } else if parens == 0 {
                if b == b'{' {
                    depth += 1;
                } else if b == b'}' {
                    depth = depth.saturating_sub(1);
                }
            }
            i += 1;
        }
    }
    out
}

pub(crate) struct Formatted {
    document: u64,
    revision: u64,
    base: Snapshot,
    output: Result<String, String>,
}
impl State {
    pub fn format_code(&mut self, tx: &mut Tx) {
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let document = doc.id;
        let revision = doc.revision.get();
        let base = doc.snapshot();
        let language = doc.language();
        if self.preview_waker().is_none() {
            // Pure/headless callers have no event-loop thread to block. Native
            // windows always have their setup waker and use Latest's bounded pool.
            let output = format(&base.text(), language);
            self.apply_formatted(
                Formatted {
                    document,
                    revision,
                    base,
                    output,
                },
                tx,
            );
        } else {
            self.transformations.request(base, move |base| {
                let output = format_shared(base.text(), language);
                Formatted {
                    document,
                    revision,
                    base,
                    output,
                }
            });
        }
    }
    pub fn poll_formatting(&mut self, tx: &mut Tx) -> bool {
        if let Some(result) = self.transformations.take() {
            self.apply_formatted(result, tx);
            true
        } else {
            false
        }
    }
    fn apply_formatted(&mut self, result: Formatted, tx: &mut Tx) {
        let Some(doc) = self.docs.get_mut(self.active) else {
            return;
        };
        if doc.id != result.document
            || doc.revision.get() != result.revision
            || doc.edit.text != result.base.text()
        {
            self.notice("Formatting cancelled because the document changed", false);
            return;
        }
        match result.output {
            Ok(source) if source != doc.edit.text => {
                let caret = doc.edit.focus;
                doc.edit.undo_group(|edit| {
                    edit.anchor = 0;
                    edit.focus = edit.text.len();
                    edit.insert(&source);
                    edit.anchor = caret.min(edit.text.len());
                    while !edit.text.is_char_boundary(edit.anchor) {
                        edit.anchor -= 1;
                    }
                    edit.focus = edit.anchor;
                });
                self.source_changed(tx);
            }
            Ok(_) => {}
            Err(error) => self.notice(error, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asynchronous_results_are_fenced_by_document_and_revision() {
        use std::time::{Duration, Instant};
        let mut state = State::default();
        state.add(
            "index.html".into(),
            "<html>\n<body>\n<p>Original</p>\n</body>\n</html>".into(),
            None,
        );
        state.setup(std::sync::Arc::new(|| {}));
        state.format_code(&mut Tx::default());
        state.docs[0].edit.insert("<!--new edit-->");
        state.source_changed(&mut Tx::default());
        let expected = state.docs[0].edit.text.clone();
        let deadline = Instant::now() + Duration::from_secs(5);
        while state.transformations.is_pending() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        state.poll_formatting(&mut Tx::default());
        assert_eq!(state.docs[0].edit.text, expected);
        state.format_code(&mut Tx::default());
        state.add("other.html".into(), "<p>Other</p>".into(), None);
        while state.transformations.is_pending() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        state.poll_formatting(&mut Tx::default());
        assert_eq!(state.docs[0].edit.text, expected);
        assert_eq!(state.docs[1].edit.text, "<p>Other</p>");
    }
    #[test]
    fn html_keeps_raw_content_attributes_inline_spacing_and_crlf() {
        let source = "<!doctype html>\r\n<html>\r\n<body>\r\n<p class = 'x'>a <b>b</b> c</p>\r\n<pre>\r\n  literal\r\n</pre>\r\n<script>\r\nconst x = '<b>x</b>';\r\n</script>\r\n</body>\r\n</html>\r\n";
        let result = format(source, "HTML").unwrap();
        assert!(result.contains("        <p class = 'x'>a <b>b</b> c</p>\r\n"));
        assert!(result.contains("<pre>\r\n  literal\r\n</pre>"));
        assert!(result.contains("<script>\r\nconst x = '<b>x</b>';\r\n</script>"));
        assert_eq!(format(&result, "HTML").unwrap(), result);
    }
    #[test]
    fn css_ignores_braces_in_comments_strings_and_urls() {
        let source = "@media screen {\n.x {\ncontent: '}'; /* { */\nbackground: url(data:image/svg+xml,{});\n}\n}\n";
        let result = format(source, "CSS").unwrap();
        assert!(result.contains("    .x {\n        content: '}'; /* { */\n        background:"));
        assert!(result.ends_with("    }\n}\n"));
        assert_eq!(format(&result, "CSS").unwrap(), result);
    }
}
