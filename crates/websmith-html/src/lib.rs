//! Byte-preserving HTML authoring. Browser DOM serialization is never saved.
use html5gum::{DefaultEmitter, Token, Tokenizer};
use std::fmt::Write as _;
use std::sync::Arc;
use std::{collections::BTreeMap, ops::Range};
use websmith_core::text::Text;
mod incremental;

#[derive(Clone, Debug)]
pub struct Element {
    pub tag: String,
    pub attributes: Arc<BTreeMap<String, String>>,
    pub parent: Option<usize>,
    pub opening: Range<usize>,
    pub content: Option<Range<usize>>,
    pub closing: Option<Range<usize>>,
    pub leaf: bool,
}

#[derive(Clone, Debug)]
pub struct Html {
    pub source: Text,
    pub elements: Vec<Element>,
    pub change: Option<TextChange>,
}

#[derive(Clone, Debug)]
pub struct TextChange {
    pub base: u64,
    pub node: usize,
    pub tag: String,
    pub original_id: Option<String>,
    pub value: Text,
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
        Self::parse_shared(source.into())
    }
    pub fn parse_shared(source: Text) -> Self {
        let mut emitter = DefaultEmitter::<usize>::new_with_span();
        emitter.naively_switch_states(true);
        let mut elements: Vec<Element> = Vec::new();
        let mut stack: Vec<usize> = Vec::new();
        for token in Tokenizer::new_with_emitter(source.as_str(), emitter).flatten() {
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
                        attributes: Arc::new(
                            tag.attributes
                                .into_iter()
                                .map(|(k, v)| {
                                    (
                                        String::from_utf8_lossy(&k).into_owned(),
                                        String::from_utf8_lossy(&v.value).into_owned(),
                                    )
                                })
                                .collect(),
                        ),
                        parent,
                        opening: tag.span.start..tag.span.end,
                        content: None,
                        closing: None,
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
                            elements[id].closing = Some(tag.span.start..tag.span.end);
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
            source,
            elements,
            change: None,
        }
    }
    /// Source IDs exist only in the browser response.
    pub fn preview(&self) -> String {
        const PREFIX: &str = " data-webryft-node=\"";
        let extra: usize = (0..self.elements.len())
            .map(|id| PREFIX.len() + id.checked_ilog10().unwrap_or(0) as usize + 2)
            .sum();
        let mut source = String::with_capacity(self.source.len() + extra);
        let mut previous = 0;
        for (id, node) in self.elements.iter().enumerate() {
            let point = node.opening.start + 1 + node.tag.len();
            source.push_str(&self.source[previous..point]);
            write!(source, "{PREFIX}{id}\"").expect("writing into a String cannot fail");
            previous = point;
        }
        source.push_str(&self.source[previous..]);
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
    /// Only explicit, balanced elements (or void tags) have a safe whole range.
    pub fn element_range(&self, id: usize) -> Result<Range<usize>, String> {
        let node = self.elements.get(id).ok_or("Element no longer exists")?;
        if matches!(
            node.tag.as_str(),
            "html" | "head" | "body" | "script" | "style"
        ) {
            return Err("Edit this document structure in Code view".into());
        }
        let end = if void(&node.tag) {
            node.opening.end
        } else {
            node.closing
                .as_ref()
                .ok_or("Element needs an explicit, balanced closing tag")?
                .end
        };
        Ok(node.opening.start..end)
    }
    pub fn remove(&self, id: usize) -> Result<Patch, String> {
        Ok(Patch {
            range: self.element_range(id)?,
            replacement: String::new(),
        })
    }
    pub fn duplicate(&self, id: usize) -> Result<Patch, String> {
        let range = self.element_range(id)?;
        // Duplicating an ID produces invalid HTML and breaks source-linked selection.
        if self
            .elements
            .iter()
            .any(|n| range.contains(&n.opening.start) && n.attributes.contains_key("id"))
        {
            return Err("Remove or change IDs in Code view before duplicating this element".into());
        }
        Ok(Patch {
            range: range.end..range.end,
            replacement: self.source[range].to_owned(),
        })
    }
    pub fn insert_after(&self, id: Option<usize>, markup: &str) -> Result<Patch, String> {
        let point = match id {
            Some(id)
                if self
                    .elements
                    .get(id)
                    .is_some_and(|n| n.tag != "body" && n.tag != "html") =>
            {
                self.element_range(id)?.end
            }
            _ => {
                self.elements
                    .iter()
                    .find(|n| n.tag == "body")
                    .and_then(|n| n.content.as_ref())
                    .ok_or("Select an element or add an explicit body in Code view")?
                    .end
            }
        };
        let newline = if self.source.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        Ok(Patch {
            range: point..point,
            replacement: format!("{newline}{}{newline}", markup.replace('\n', newline)),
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
    #[test]
    fn structural_patches_preserve_siblings_comments_and_raw_source() {
        let source = "<!--keep--><html><body><p class = 'a'>One <b>two</b></p><img src='x'><script>x='<p>'</script></body></html>";
        let html = Html::parse(source);
        assert_eq!(
            apply(source, html.remove(2).unwrap()),
            source.replace("<p class = 'a'>One <b>two</b></p>", "")
        );
        assert_eq!(
            apply(source, html.duplicate(4).unwrap()),
            source.replace("<img src='x'>", "<img src='x'><img src='x'>")
        );
        assert_eq!(
            apply(source, html.insert_after(Some(4), "<hr>").unwrap()),
            source.replace("<img src='x'>", "<img src='x'>\n<hr>\n")
        );
        assert!(html.remove(1).is_err());
        assert!(html.remove(5).is_err());
        assert!(Html::parse("<p>unclosed").remove(0).is_err());
        assert!(Html::parse("<p><b>x</p>").remove(0).is_err());
        assert!(Html::parse("<p id='unique'>x</p>").duplicate(0).is_err());
    }
}
