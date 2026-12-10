//! Isolated WebView2 document preview and rendering.
use std::{collections::BTreeMap, path::PathBuf};
use websmith_core::text::Text;
mod assets;
mod semantics;
pub use semantics::{Semantics, TextDelta};

#[cfg(windows)]
#[allow(unsafe_code)]
mod native;
#[cfg(windows)]
pub use native::{Host, close_all};

#[derive(Clone)]
pub struct Page {
    pub root: PathBuf,
    pub url: String,
    pub html: Text,
    pub revision: u64,
    pub live: bool,
    pub overrides: BTreeMap<String, Text>,
    pub source_token: Option<u64>,
    pub semantics: Option<std::sync::Arc<Semantics>>,
    pub text_delta: Option<TextDelta>,
}

#[derive(Debug)]
pub enum Event {
    AssetsReady,
    Script(u64, String),
    Capture(u64, Vec<u8>),
    Ready,
    Loaded(u64),
    Message(serde_json::Value),
    Error(String),
    Navigate(String, bool),
    Shortcut(u32, bool),
}

pub fn local_navigation(
    root: &std::path::Path,
    uri: &str,
) -> std::io::Result<(PathBuf, Option<String>)> {
    let path = assets::resolve(root, uri)?;
    let url = url::Url::parse(uri).map_err(std::io::Error::other)?;
    let fragment = url.fragment().map(|s| {
        percent_encoding::percent_decode_str(s)
            .decode_utf8_lossy()
            .into_owned()
    });
    Ok((path, fragment))
}

/// Local requests are confined to the selected project; paths are URL encoded.
pub fn document_url(relative: &std::path::Path, revision: u64) -> Result<String, String> {
    let mut url = url::Url::parse("https://webryft.local/").map_err(|e| e.to_string())?;
    {
        let mut parts = url
            .path_segments_mut()
            .map_err(|_| "Invalid preview origin")?;
        parts.clear();
        for part in relative.components() {
            match part {
                std::path::Component::Normal(p) => {
                    parts.push(&p.to_string_lossy());
                }
                _ => return Err("Document must be inside the preview root".into()),
            }
        }
    }
    url.set_query(Some(&format!("__webryft_revision={revision}")));
    Ok(url.into())
}
