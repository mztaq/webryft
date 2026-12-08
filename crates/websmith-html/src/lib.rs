//! Byte-preserving HTML authoring. Browser DOM serialization is never saved.
use html5gum::{DefaultEmitter, Token, Tokenizer};
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub attributes: BTreeMap<String, String>,
    pub parent: Option<usize>,
    pub opening: Range<usize>,
    pub content: Option<Range<usize>>,
    pub leaf: bool,
}

#[derive(Clone, Debug)]
pub struct Html {
    pub source: String,
    pub elements: Vec<Element>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Patch {
    pub range: Range<usize>,
    pub replacement: String,
}

fn void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}
fn escape(value: &str, attribute: bool) -> String {
    let mut out = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if attribute {
        out = out.replace('"', "&quot;").replace('\'', "&#39;");
    }
    out
}
impl Html {
    pub fn parse(source: &str) -> Self {
        let mut emitter = DefaultEmitter::<usize>::new_with_span();
        emitter.naively_switch_states(true);
        let mut elements: Vec<Element> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        for token in Tokenizer::new_with_emitter(source, emitter).flatten() {
            match token {
                Token::StartTag(tag) => {
                    let name = String::from_utf8_lossy(&tag.name).into_owned();
                    let parent = stack.last().copied();
                    if let Some(p) = parent {
                        elements[p].leaf = false;
                    }
                    let id = elements.len();
                    let is_void = void(&name);
                    elements.push(Element {
                        tag: name,
                        attributes: tag
                            .attributes
                            .into_iter()
                            .map(|(k, v)| {
                                (
                                    String::from_utf8_lossy(&k).into_owned(),
                                    String::from_utf8_lossy(&v.value).into_owned(),
                                )
                            })
                            .collect(),
                        parent,
                        opening: tag.span.start..tag.span.end,
                        content: None,
                        leaf: true,
                    });
                    if !is_void {
                        stack.push(id);
                    }
                }
                Token::EndTag(tag) => {
                    let name = String::from_utf8_lossy(&tag.name);
                    if let Some(position) = stack.iter().rposition(|&id| elements[id].tag == name) {
                        let id = stack[position];
                        if position + 1 == stack.len() {
                            elements[id].content = Some(elements[id].opening.end..tag.span.start);
                        }
                        stack.truncate(position);
                    }
                }
                Token::Comment(_) | Token::ProcessingInstruction(_) => {
                    if let Some(&id) = stack.last() {
                        elements[id].leaf = false;
                    }
                }
                _ => {}
            }
        }
        Self {
            source: source.into(),
            elements,
        }
    }
    /// Source IDs exist only in the browser response.
    pub fn preview(&self) -> String {
        let mut source = self.source.clone();
        for (id, node) in self.elements.iter().enumerate().rev() {
            source.insert_str(
                node.opening.start + 1 + node.tag.len(),
                &format!(" data-webryft-node=\"{id}\""),
            );
        }
        source
    }
    pub fn text(&self, id: usize, value: &str) -> Result<Patch, String> {
        let node = self.elements.get(id).ok_or("Element no longer exists")?;
        if !node.leaf || matches!(node.tag.as_str(), "script" | "style" | "textarea" | "title") {
            return Err("Edit this element's source to preserve its nested markup".into());
        }
        Ok(Patch {
            range: node
                .content
                .clone()
                .ok_or("Element has no unambiguous text range")?,
            replacement: escape(value, false),
        })
    }
    pub fn attribute(&self, id: usize, name: &str, value: &str) -> Result<Patch, String> {
        if !matches!(
            name,
            "id" | "class"
                | "href"
                | "src"
                | "alt"
                | "title"
                | "width"
                | "height"
                | "colspan"
                | "rowspan"
                | "style"
                | "content"
                | "name"
                | "controls"
                | "poster"
        ) {
            return Err("Unsupported visual attribute".into());
        }
        let node = self.elements.get(id).ok_or("Element no longer exists")?;
        let tag = &self.source[node.opening.clone()];
        let bytes = tag.as_bytes();
        let mut i = node.tag.len() + 1;
        let mut found = None;
        while i < bytes.len() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || matches!(bytes[i], b'>' | b'/') {
                break;
            }
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'=' | b'>' | b'/')
            {
                i += 1;
            }
            let key = &tag[start..i];
            let name_end = i;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if bytes.get(i) == Some(&b'=') {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if let Some(&quote @ (b'"' | b'\'')) = bytes.get(i) {
                    i += 1;
                    while i < bytes.len() && bytes[i] != quote {
                        i += 1;
                    }
                    if i == bytes.len() {
                        return Err("Unterminated attribute; correct it in Code view".into());
                    }
                    i += 1;
                } else {
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                }
            } else {
                i = name_end;
            }
            if key.eq_ignore_ascii_case(name) {
                if found.is_some() {
                    return Err("Duplicate attribute; correct it in Code view".into());
                }
                found = Some(start..i);
            }
            if i == start {
                return Err("Malformed start tag".into());
            }
        }
        let replacement = format!("{name}=\"{}\"", escape(value, true));
        Ok(if let Some(range) = found {
            Patch {
                range: node.opening.start + range.start..node.opening.start + range.end,
                replacement,
            }
        } else {
            let at = node.opening.start + node.tag.len() + 1;
            Patch {
                range: at..at,
                replacement: format!(" {replacement}"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apply(source: &str, patch: Patch) -> String {
        let mut s = source.to_owned();
        s.replace_range(patch.range, &patch.replacement);
        s
    }
    #[test]
    fn preserves_surrounding_bytes_and_raw_text() {
        let source = "\u{feff}<!doctype html>\r\n<!--keep--><h1 class = 'old' data-x=abc>Hello &amp; goodbye</h1><script>const s='<p>not a node</p>';</script>";
        let html = Html::parse(source);
        assert_eq!(html.elements.len(), 2);
        assert_eq!(
            &source[html.elements[0].opening.clone()],
            "<h1 class = 'old' data-x=abc>"
        );
        assert_eq!(
            apply(source, html.text(0, "Fish < chips").unwrap()),
            source.replace("Hello &amp; goodbye", "Fish &lt; chips")
        );
        assert_eq!(
            apply(source, html.attribute(0, "class", "new").unwrap()),
            source.replace("class = 'old'", "class=\"new\"")
        );
        assert!(html.text(1, "unsafe").is_err());
    }
    #[test]
    fn rejects_lossy_edits_and_duplicate_attributes() {
        let html = Html::parse("<p>A<!--keep--><b>B</b></p><img alt='a' ALT='b'>");
        assert!(html.text(0, "loss").is_err());
        assert!(html.attribute(2, "alt", "c").is_err());
        assert!(Html::parse("<p><em>x</p>").text(0, "loss").is_err());
    }
}
