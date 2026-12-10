//! CSS parsing, selectors and stylesheet editing.

/// Split at top-level delimiters, respecting strings, escapes, comments and functions.
fn delimiters(source: &str, delimiter: u8) -> Result<Vec<usize>, String> {
    let b = source.as_bytes();
    let mut out = Vec::new();
    let mut quote = None;
    let mut depth = 0;
    let mut i = 0;
    while i < b.len() {
        if let Some(q) = quote {
            if b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == q {
                quote = None;
            }
        } else if b[i] == b'\\' {
            i += 2;
            continue;
        } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < b.len() && &b[i..i + 2] != b"*/" {
                i += 1;
            }
            if i + 1 >= b.len() {
                return Err("Unterminated CSS comment".into());
            }
            i += 2;
            continue;
        } else {
            match b[i] {
                b'\'' | b'"' => quote = Some(b[i]),
                b'(' => depth += 1,
                b')' => {
                    if depth == 0 {
                        return Err("Unbalanced CSS value".into());
                    }
                    depth -= 1;
                }
                c if c == delimiter && depth == 0 => out.push(i),
                b'{' | b'}' => return Err("Use Code view for CSS blocks".into()),
                _ => {}
            }
        }
        i += 1;
    }
    if quote.is_some() || depth != 0 {
        return Err("Unbalanced CSS value".into());
    }
    Ok(out)
}

/// Replace only the effective declaration; preserve unrelated declarations/comments.
/// Duplicate declarations are rejected rather than silently destroying fallbacks.
pub fn set_property(style: &str, name: &str, value: &str) -> Result<String, String> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-') {
        return Err("Enter a CSS property name".into());
    }
    if !delimiters(value, b';')?.is_empty() {
        return Err("Enter one CSS value".into());
    }
    let mut start = 0;
    let mut found = None;
    let mut ends = delimiters(style, b';')?;
    ends.push(style.len());
    for end in ends {
        let declaration = &style[start..end];
        if let Some(colon) = delimiters(declaration, b':')?.first().copied() {
            let key = declaration[..colon].trim();
            if if name.starts_with("--") {
                key == name
            } else {
                key.eq_ignore_ascii_case(name)
            } {
                if found.is_some() {
                    return Err(
                        "Multiple fallback declarations; edit this property in Code view".into(),
                    );
                }
                let raw = &declaration[colon + 1..];
                let leading = raw.len() - raw.trim_start().len();
                let trailing = raw.len() - raw.trim_end().len();
                found = Some(start + colon + 1 + leading..end - trailing);
            }
        }
        start = end + 1;
    }
    let mut result = style.to_owned();
    if let Some(range) = found {
        result.replace_range(range, value.trim());
    } else {
        if !result.trim().is_empty() && !result.trim_end().ends_with(';') {
            result.push(';');
        }
        if !result.is_empty() {
            result.push(' ');
        }
        result.push_str(&format!("{name}: {};", value.trim()));
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_unknown_declarations_and_quoted_delimiters() {
        assert_eq!(
            set_property("font-family: Foo\\;Bar; color:red", "font-family", "Arial").unwrap(),
            "font-family: Arial; color:red"
        );
        assert_eq!(
            set_property("--Foo: red;", "--foo", "blue").unwrap(),
            "--Foo: red; --foo: blue;"
        );
        assert_eq!(
            set_property(
                "color: red; background: url('a;b.png'); --x: 1;",
                "color",
                "navy"
            )
            .unwrap(),
            "color: navy; background: url('a;b.png'); --x: 1;"
        );
        assert!(set_property("color:red;color:blue", "color", "green").is_err());
        assert!(set_property("", "width", "2px; color:red").is_err());
        assert!(set_property("", "width", "calc(2px").is_err());
    }
}
