//! Debounced recovery journal: no polling while idle and no UI-thread disk writes.
use rune::Waker;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    pub name: String,
    pub path: Option<PathBuf>,
    pub source: String,
    pub saved: String,
}

enum Event {
    Put(u64, Draft),
    Remove(u64),
    Clear,
    Flush(mpsc::Sender<Result<(), String>>),
}

pub struct Recovery {
    sender: mpsc::Sender<Event>,
    errors: mpsc::Receiver<String>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Recovery {
    pub fn start(directory: PathBuf) -> io::Result<(Self, Vec<Draft>)> {
        fs::create_dir_all(&directory)?;
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("recovery.lock"))?;
        lock.try_lock().map_err(io::Error::other)?;
        let path = directory.join("recovery.json");
        let loaded = match fs::read_to_string(&path) {
            Ok(source) => serde_json::from_str(&source).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let (sender, receiver) = mpsc::channel();
        let (errors_tx, errors) = mpsc::channel();
        let waker: Arc<Mutex<Option<Waker>>> = Arc::default();
        let worker_waker = waker.clone();
        std::thread::Builder::new()
            .name("webryft-recovery".into())
            .spawn(move || {
                let _lock = lock;
                let mut drafts = BTreeMap::new();
                let mut pending = false;
                loop {
                    let event = if pending {
                        receiver.recv_timeout(Duration::from_millis(600))
                    } else {
                        receiver
                            .recv()
                            .map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                    };
                    match event {
                        Ok(Event::Put(id, draft)) => {
                            drafts.insert(id, draft);
                            pending = true;
                        }
                        Ok(Event::Remove(id)) => {
                            drafts.remove(&id);
                            pending = true;
                        }
                        Ok(Event::Clear) => {
                            drafts.clear();
                            pending = true;
                        }
                        Ok(Event::Flush(answer)) => {
                            let result = write(&path, &drafts).map_err(|e| e.to_string());
                            let _ = answer.send(result);
                            pending = false;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Err(error) = write(&path, &drafts) {
                                let _ = errors_tx.send(error.to_string());
                                if let Ok(slot) = worker_waker.lock()
                                    && let Some(wake) = slot.as_ref()
                                {
                                    wake();
                                }
                            }
                            pending = false;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            if pending {
                                let _ = write(&path, &drafts);
                            }
                            break;
                        }
                    }
                }
            })?;
        Ok((
            Self {
                sender,
                errors,
                waker,
            },
            loaded,
        ))
    }

    pub fn set_waker(&self, waker: Waker) {
        if let Ok(mut slot) = self.waker.lock() {
            *slot = Some(waker);
        }
    }
    pub fn put(&self, id: u64, draft: Draft) {
        let _ = self.sender.send(Event::Put(id, draft));
    }
    pub fn remove(&self, id: u64) {
        let _ = self.sender.send(Event::Remove(id));
    }
    pub fn clear(&self) {
        let _ = self.sender.send(Event::Clear);
    }
    pub fn error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
    pub fn flush(&self) -> Result<(), String> {
        let (sender, receiver) = mpsc::channel();
        self.sender
            .send(Event::Flush(sender))
            .map_err(|e| e.to_string())?;
        receiver
            .recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    }
}

fn write(path: &std::path::Path, drafts: &BTreeMap<u64, Draft>) -> io::Result<()> {
    let source = serde_json::to_string(&drafts.values().collect::<Vec<_>>())?;
    let previous = fs::read_to_string(path).ok();
    websmith_core::saving::save(path, &source, previous.as_deref())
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
