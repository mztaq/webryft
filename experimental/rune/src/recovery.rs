//! Coalesced persistent recovery snapshots; no document copies or disk I/O on input.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use websmith_core::text::{Snapshot, Text};
mod worker;
#[cfg(test)]
use std::fs;
pub use worker::Recovery;

#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    pub path: Option<PathBuf>,
    pub source: Snapshot,
    pub saved: Text,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_preserves_original_source_and_discard_removes_the_draft() {
        let dir = tempfile::tempdir().unwrap();
        let (journal, loaded) = Recovery::start(dir.path().into()).unwrap();
        assert!(loaded.is_empty());
        assert!(Recovery::start(dir.path().into()).is_err());
        journal.put(
            1,
            Draft {
                name: "index.html".into(),
                path: None,
                source: "edited".into(),
                saved: "original".into(),
            },
        );
        journal.flush().unwrap();
        let saved: Vec<Draft> =
            serde_json::from_str(&fs::read_to_string(dir.path().join("recovery.json")).unwrap())
                .unwrap();
        assert_eq!(saved[0].source, "edited");
        assert_eq!(saved[0].saved, "original");
        journal.remove(1);
        journal.flush().unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("recovery.json")).unwrap(),
            "[]"
        );
    }
}
