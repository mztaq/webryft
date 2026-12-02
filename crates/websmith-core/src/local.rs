//! Local project and document operations.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub directory: bool,
}

pub fn entries(folder: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(folder)? {
        let item = item?;
        let kind = item.file_type()?;
        if kind.is_dir() || kind.is_file() {
            entries.push(Entry {
                path: item.path(),
                directory: kind.is_dir(),
            });
        }
    }
    entries.sort_by(|a, b| {
        b.directory.cmp(&a.directory).then_with(|| {
            a.path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
                .cmp(
                    &b.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase(),
                )
        })
    });
    Ok(entries)
}

pub fn read_text(path: &Path) -> io::Result<String> {
    let source = fs::read_to_string(path)?;
    if source.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Not a text file",
        ));
    }
    Ok(source)
}

pub fn create_static_site(folder: &Path) -> io::Result<()> {
    if fs::read_dir(folder)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Choose an empty folder for a new website",
        ));
    }
    let files = [
        (
            "index.html",
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <meta charset=\"UTF-8\">\n    <title>My website</title>\n    <link rel=\"stylesheet\" href=\"style.css\">\n</head>\n<body>\n    <h1>Welcome</h1>\n    <script src=\"script.js\"></script>\n</body>\n</html>\n",
        ),
        ("style.css", "body {\n    font-family: sans-serif;\n}\n"),
        ("script.js", ""),
    ];
    let mut created = Vec::new();
    for (name, source) in files {
        let path = folder.join(name);
        let result = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        let result = match result {
            Ok(mut file) => {
                created.push(path);
                file.write_all(source.as_bytes())
            }
            Err(error) => Err(error),
        };
        if let Err(error) = result {
            for path in created {
                let _ = fs::remove_file(path);
            }
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_site_without_overwriting() {
        let folder = std::env::temp_dir().join(format!(
            "websmith-site-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        fs::create_dir(&folder).unwrap();
        create_static_site(&folder).unwrap();
        assert_eq!(entries(&folder).unwrap().len(), 3);
        let original = read_text(&folder.join("index.html")).unwrap();
        assert!(original.contains("style.css"));
        assert!(create_static_site(&folder).is_err());
        assert_eq!(read_text(&folder.join("index.html")).unwrap(), original);
        fs::remove_dir_all(folder).unwrap();
    }
}
