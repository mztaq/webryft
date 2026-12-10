//! Durable, source-preserving writes shared by native frontends.
//!
//! Prepare the entire replacement beside the destination before renaming it. A failed
//! write leaves the original intact. Existing files require the caller's last-read
//! bytes; Save As uses no-clobber creation. This is optimistic conflict detection,
//! not a filesystem transaction against other processes.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

pub fn save(path: &Path, source: &str, expected: Option<&str>) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(
            "Saving through symbolic links is not supported",
        ));
    }
    let mut replacement = tempfile::NamedTempFile::new_in(parent)?;
    replacement.write_all(source.as_bytes())?;
    if let Ok(metadata) = fs::metadata(path) {
        replacement
            .as_file()
            .set_permissions(metadata.permissions())?;
    }
    replacement.as_file().sync_all()?;
    match expected {
        Some(expected) => {
            if fs::read(path)? != expected.as_bytes() {
                return Err(io::Error::other(
                    "File changed on disk. Use Save As to keep your edits.",
                ));
            }
            replacement.persist(path).map_err(|e| e.error)?;
        }
        None => {
            replacement.persist_noclobber(path).map_err(|e| e.error)?;
        }
    }
    Ok(())
}

/// Keep an untouched document byte-for-byte, and preserve its dominant newline style.
pub fn source_for_save(original: &str, editor: &str) -> String {
    if original == editor {
        return original.into();
    }
    let normalized = editor.replace("\r\n", "\n");
    if original.contains("\r\n") {
        normalized.replace('\n', "\r\n")
    } else {
        normalized
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_refuses_external_changes_and_save_as_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.html");
        save(&path, "original", None).unwrap();
        assert!(save(&path, "overwrite", None).is_err());
        fs::write(&path, "external").unwrap();
        assert!(save(&path, "my edits", Some("original")).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        save(&path, "my edits", Some("external")).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "my edits");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn round_trip_preserves_bom_unicode_newlines_and_unrelated_source() {
        let original = "\u{feff}<!-- keep -->\r\n<p title='é'>Hello</p>\r\n";
        assert_eq!(source_for_save(original, original), original);
        let edited = original.replace("Hello", "World").replace("\r\n", "\n");
        assert_eq!(
            source_for_save(original, &edited),
            original.replace("Hello", "World")
        );
    }
}
