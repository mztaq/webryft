use super::*;

impl Html {
    /// Reuse lexical structure only for a proven plain-data leaf edit. All tag,
    /// comment, raw-text, ambiguous and structural changes use the full tokenizer.
    pub fn reparse(&self, source: Text) -> Self {
        if self.source == source {
            let mut result = self.clone();
            result.change = None;
            return result;
        }
        let old = self.source.as_bytes();
        let new = source.as_bytes();
        let mut start = websmith_core::text::common_prefix(old, new);
        while !self.source.is_char_boundary(start) || !source.is_char_boundary(start) {
            start -= 1;
        }
        let mut suffix = websmith_core::text::common_suffix(&old[start..], &new[start..]);
        while !self.source.is_char_boundary(old.len() - suffix)
            || !source.is_char_boundary(new.len() - suffix)
        {
            suffix -= 1;
        }
        let old_end = old.len() - suffix;
        let new_end = new.len() - suffix;
        let target = self.elements.iter().enumerate().find(|(_, n)| {
            n.leaf
                && !matches!(n.tag.as_str(), "script" | "style" | "title" | "textarea")
                && n.content.as_ref().is_some_and(|r| {
                    r.start <= start && old_end <= r.end && !self.source[r.clone()].contains('<')
                })
        });
        let Some((id, node)) = target else {
            return Self::parse_shared(source);
        };
        if source[start..new_end].contains('<') {
            return Self::parse_shared(source);
        }
        let shift = new.len() as isize - old.len() as isize;
        let old_content = node.content.as_ref().unwrap();
        let end = old_content.end.checked_add_signed(shift).unwrap();
        let raw = &source[old_content.start..end];
        let value = if raw.len() <= 64 * 1024 {
            let mut decoded = String::new();
            for token in Tokenizer::new(raw).flatten() {
                if let Token::String(text) = token {
                    decoded.push_str(&String::from_utf8_lossy(&text));
                } else {
                    return Self::parse_shared(source);
                }
            }
            Some(decoded.into())
        } else {
            None
        };
        let original_id = node
            .attributes
            .get("id")
            .filter(|value| {
                self.elements
                    .iter()
                    .filter(|n| n.attributes.get("id") == Some(*value))
                    .count()
                    == 1
            })
            .cloned();
        let tag = node.tag.clone();
        let mut elements = self.elements.clone();
        let shifted = |point: usize| {
            point
                .checked_add_signed(shift)
                .expect("Validated source span shift")
        };
        for node in &mut elements {
            if node.opening.start >= old_end {
                node.opening = shifted(node.opening.start)..shifted(node.opening.end);
            }
            if let Some(range) = &mut node.content {
                if range.start > start {
                    range.start = shifted(range.start);
                }
                if range.end >= old_end {
                    range.end = shifted(range.end);
                }
            }
            if let Some(range) = &mut node.closing
                && range.start >= old_end
            {
                *range = shifted(range.start)..shifted(range.end);
            }
        }
        Self {
            change: value.map(|value| TextChange {
                base: self.source.identity(),
                node: id,
                tag,
                original_id,
                value,
            }),
            source,
            elements,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn same_model(actual: &Html, full: &Html) {
        assert_eq!(actual.source, full.source);
        assert_eq!(actual.elements.len(), full.elements.len());
        for (a, b) in actual.elements.iter().zip(&full.elements) {
            assert_eq!(
                (
                    &a.tag,
                    &a.attributes,
                    a.parent,
                    &a.opening,
                    &a.content,
                    &a.closing,
                    a.leaf
                ),
                (
                    &b.tag,
                    &b.attributes,
                    b.parent,
                    &b.opening,
                    &b.content,
                    &b.closing,
                    b.leaf
                )
            );
        }
        assert_eq!(actual.preview(), full.preview());
    }
    #[test]
    fn incremental_spans_match_full_tokenization_for_text_entities_and_unicode() {
        let source = "<!doctype html><!--keep--><html><body><h1 id='title'>é coast</h1><p></p><p>Later</p><script>let x='<h1>';</script></body></html>";
        let old = Html::parse(source);
        for value in [
            "🌊 ساحل",
            "è",
            "x &amp; y",
            "",
            "&lt;tag&gt;",
            "multi\nline",
        ] {
            let next = source.replace("é coast", value);
            let updated = old.reparse(next.clone().into());
            assert!(updated.change.is_some());
            same_model(&updated, &Html::parse(&next));
        }
        let next = source.replace("<p></p>", "<p>Inserted</p>");
        same_model(&old.reparse(next.clone().into()), &Html::parse(&next));
    }
    #[test]
    fn structural_and_ambiguous_changes_fall_back_to_the_exact_tokenizer() {
        for source in [
            "<p>before</p><p>after</p>",
            "<script>before</script>",
            "<p>before<!--keep--></p>",
            "<p>before",
            "<p>a < 2</p>",
        ] {
            let next = source
                .replace("before", "<b>new</b>")
                .replace("a < 2", "a < 3");
            let updated = Html::parse(source).reparse(next.clone().into());
            assert!(updated.change.is_none());
            same_model(&updated, &Html::parse(&next));
        }
    }
}
