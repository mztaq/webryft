//! Conservative navigation signatures, prepared once away from the UI thread.
use std::sync::Arc;
use websmith_core::text::Text;

#[derive(Debug, PartialEq, Eq)]
pub struct Semantics {
    scripts: Vec<Text>,
    bases: Vec<Text>,
    metas: Vec<Text>,
}
impl Semantics {
    pub fn new(html: &str) -> Self {
        let lower = html.to_ascii_lowercase();
        Self {
            scripts: fragments(html, &lower, "script"),
            bases: fragments(html, &lower, "base"),
            metas: fragments(html, &lower, "meta"),
        }
    }
    pub fn compatible(a: &Arc<Self>, b: &Arc<Self>, live: bool) -> bool {
        Arc::ptr_eq(a, b)
            || (a.bases == b.bases && a.metas == b.metas && (!live || a.scripts == b.scripts))
    }
}
fn fragments(html: &str, lower: &str, tag: &str) -> Vec<Text> {
    let mut start = 0;
    let mut result = vec![];
    let prefix = format!("<{tag}");
    while let Some(at) = lower[start..].find(&prefix) {
        let at = start + at;
        let end = if tag == "script" {
            lower[at..].find("</script>").map(|n| at + n + 9)
        } else {
            lower[at..].find('>').map(|n| at + n + 1)
        }
        .unwrap_or(html.len());
        result.push(html[at..end].to_owned().into());
        start = end;
        if start == html.len() {
            break;
        }
    }
    result
}

/// Bounded data-only update, checked against source identity and browser revision.
#[derive(Clone)]
pub struct TextDelta {
    pub base: u64,
    pub node: usize,
    pub tag: String,
    pub original_id: Option<String>,
    pub value: Text,
}
