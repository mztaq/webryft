//! Local resources are resolved off the UI thread and confined to a project root.
use std::{io, path::Path};

pub fn resolve(root: &Path, uri: &str) -> io::Result<std::path::PathBuf> {
    let url = url::Url::parse(uri).map_err(io::Error::other)?;
    if url.scheme() != "https" || url.host_str() != Some("webryft.local") {
        return Err(io::Error::other("Invalid preview origin"));
    }
    let mut path = root.to_owned();
    for segment in url
        .path_segments()
        .ok_or_else(|| io::Error::other("Invalid asset path"))?
    {
        let segment = percent_encoding::percent_decode_str(segment)
            .decode_utf8()
            .map_err(io::Error::other)?;
        if segment.is_empty() {
            continue;
        }
        if segment == "."
            || segment == ".."
            || segment.contains(['/', '\\', ':', '\0'])
            || segment.ends_with(['.', ' '])
        {
            return Err(io::Error::other("Invalid asset path"));
        }
        path.push(segment.as_ref());
    }
    let path = path.canonicalize()?;
    if !path.starts_with(root.canonicalize()?) {
        return Err(io::Error::other("Asset is outside the selected project"));
    }
    let metadata = path.metadata()?;
    if !metadata.is_file() || metadata.len() > 128 * 1024 * 1024 {
        return Err(io::Error::other("Asset is not a file or exceeds 128 MiB"));
    }
    Ok(path)
}

pub fn read(root: &Path, uri: &str) -> io::Result<(Vec<u8>, &'static str)> {
    let path = resolve(root, uri)?;
    let mime = match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    };
    Ok((std::fs::read(path)?, mime))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_traversal_encoded_separators_and_alternate_streams() {
        for path in ["%2e%2e/secret", "a%2fb", "a%5cb", "a%3ab", "a%00b", "a."] {
            assert!(read(Path::new("."), &format!("https://webryft.local/{path}")).is_err());
        }
    }
}
