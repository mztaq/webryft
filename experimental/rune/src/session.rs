//! Local preferences. Read the old project's history once without changing it.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub light: bool,
    pub reduced_motion: bool,
    pub discord: crate::discord::Preferences,
    pub exam_mode: bool,
    pub recent_files: Vec<PathBuf>,
    pub recent_projects: Vec<PathBuf>,
}

pub fn directory() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))?;
    Some(base.join("Webryft"))
}

pub fn load() -> Session {
    let Some(dir) = directory() else {
        return Session::default();
    };
    if let Ok(bytes) = std::fs::read(dir.join("session.json")) {
        return serde_json::from_slice(&bytes).unwrap_or_default();
    }
    let recent_projects = dir
        .parent()
        .and_then(|p| std::fs::read_to_string(p.join("Websmith/recent-projects.txt")).ok())
        .map(|s| {
            s.lines()
                .map(PathBuf::from)
                .filter(|p| p.is_dir())
                .take(12)
                .collect()
        })
        .unwrap_or_default();
    Session {
        recent_projects,
        ..Session::default()
    }
}

pub fn remember(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|p| p != &path);
    list.insert(0, path);
    list.truncate(12);
}

pub fn store(session: &Session) -> std::io::Result<()> {
    let dir = directory().ok_or_else(|| std::io::Error::other("No application data directory"))?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("session.json");
    let source = serde_json::to_string_pretty(session)?;
    let previous = std::fs::read_to_string(&path).ok();
    websmith_core::saving::save(&path, &source, previous.as_deref())
}
