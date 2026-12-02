//! Small, local-only recent project history.

use std::path::{Path, PathBuf};

fn history_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    Some(base.join("Websmith").join("recent-projects.txt"))
}

pub fn load_recent() -> Vec<PathBuf> {
    history_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|source| {
            source
                .lines()
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
                .take(12)
                .collect()
        })
        .unwrap_or_default()
}

pub fn save_recent(projects: &[PathBuf]) {
    let Some(path) = history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let source = projects
        .iter()
        .map(PathBuf::as_path)
        .filter_map(Path::to_str)
        .filter(|path| !path.contains(['\n', '\r']))
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(path, source);
}
