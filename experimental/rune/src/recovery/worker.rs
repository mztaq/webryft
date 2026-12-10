use super::Draft;
use rune::Waker;
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::{self, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const QUIET: Duration = Duration::from_millis(600);
const MAX_PENDING: Duration = Duration::from_secs(2);
type Answer = mpsc::Sender<Result<(), String>>;
#[derive(Default)]
struct Mailbox {
    drafts: BTreeMap<u64, Draft>,
    first: Option<Instant>,
    last: Option<Instant>,
    flush: Vec<Answer>,
}
impl Mailbox {
    fn changed(&mut self) {
        let now = Instant::now();
        self.first.get_or_insert(now);
        self.last = Some(now);
    }
    fn due(&self) -> Option<Instant> {
        self.first
            .zip(self.last)
            .map(|(first, last)| (first + MAX_PENDING).min(last + QUIET))
    }
}
pub struct Recovery {
    mailbox: Arc<Mutex<Mailbox>>,
    wake: mpsc::SyncSender<()>,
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
        let loaded = match fs::File::open(&path) {
            Ok(file) => serde_json::from_reader(BufReader::new(file)).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        let mailbox: Arc<Mutex<Mailbox>> = Arc::default();
        let worker_mailbox = mailbox.clone();
        let (wake, receiver) = mpsc::sync_channel(1);
        let (errors_tx, errors) = mpsc::sync_channel(1);
        let waker: Arc<Mutex<Option<Waker>>> = Arc::default();
        let worker_waker = waker.clone();
        std::thread::Builder::new()
            .name("webryft-recovery".into())
            .spawn(move || {
                let _lock = lock;
                loop {
                    let due = { worker_mailbox.lock().unwrap().due() };
                    let disconnected = match due {
                        Some(due) => matches!(
                            receiver.recv_timeout(due.saturating_duration_since(Instant::now())),
                            Err(mpsc::RecvTimeoutError::Disconnected)
                        ),
                        None => receiver.recv().is_err(),
                    };
                    let batch = {
                        let mut state = worker_mailbox.lock().unwrap();
                        if !disconnected
                            && state.flush.is_empty()
                            && state.due().is_none_or(|at| at > Instant::now())
                        {
                            continue;
                        }
                        if state.first.is_none() && state.flush.is_empty() {
                            None
                        } else {
                            // Only immutable snapshots and small metadata clone here.
                            // New UI edits replace one mailbox entry while I/O runs.
                            state.first = None;
                            state.last = None;
                            Some((state.drafts.clone(), std::mem::take(&mut state.flush)))
                        }
                    };
                    if let Some((drafts, answers)) = batch {
                        let result = write(&path, &drafts).map_err(|e| e.to_string());
                        if let Err(error) = &result {
                            let _ = errors_tx.try_send(error.clone());
                            if let Some(wake) = worker_waker.lock().unwrap().as_ref() {
                                wake();
                            }
                        }
                        for answer in answers {
                            let _ = answer.send(result.clone());
                        }
                    }
                    if disconnected {
                        break;
                    }
                }
            })?;
        Ok((
            Self {
                mailbox,
                wake,
                errors,
                waker,
            },
            loaded,
        ))
    }
    pub fn set_waker(&self, waker: Waker) {
        *self.waker.lock().unwrap() = Some(waker);
    }
    pub fn put(&self, id: u64, draft: Draft) {
        let mut state = self.mailbox.lock().unwrap();
        state.drafts.insert(id, draft);
        state.changed();
        drop(state);
        let _ = self.wake.try_send(());
    }
    pub fn remove(&self, id: u64) {
        let mut state = self.mailbox.lock().unwrap();
        state.drafts.remove(&id);
        state.changed();
        drop(state);
        let _ = self.wake.try_send(());
    }
    pub fn clear(&self) {
        let mut state = self.mailbox.lock().unwrap();
        state.drafts.clear();
        state.changed();
        drop(state);
        let _ = self.wake.try_send(());
    }
    pub fn error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
    pub fn flush(&self) -> Result<(), String> {
        let (sender, receiver) = mpsc::channel();
        let mut state = self.mailbox.lock().unwrap();
        if state.flush.len() >= 8 {
            return Err("Too many pending recovery barriers".into());
        }
        state.flush.push(sender);
        drop(state);
        let _ = self.wake.try_send(());
        receiver
            .recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    }
}
fn write(path: &Path, drafts: &BTreeMap<u64, Draft>) -> io::Result<()> {
    // This private journal is protected by the process-lifetime writer lock.
    // Normal document saving keeps its separate conflict-aware atomic protocol.
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(io::Error::other(
            "Recovery journal cannot be a symbolic link",
        ));
    }
    let mut temporary = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    if let Ok(metadata) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(metadata.permissions())?;
    }
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        serde_json::to_writer(&mut writer, &drafts.values().collect::<Vec<_>>())?;
        writer.flush()?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist(path).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_edits_cannot_extend_the_first_flush_deadline() {
        let first = Instant::now();
        let mut state = Mailbox {
            first: Some(first),
            last: Some(first),
            ..Default::default()
        };
        state.last = Some(first + Duration::from_secs(1));
        assert_eq!(state.due(), Some(first + Duration::from_millis(1600)));
        state.last = Some(first + Duration::from_millis(1900));
        assert_eq!(state.due(), Some(first + MAX_PENDING));
    }
    #[test]
    fn journal_writes_while_typing_and_coalesces_to_the_latest_snapshot() {
        let dir = tempfile::tempdir().unwrap();
        let (journal, _) = Recovery::start(dir.path().to_owned()).unwrap();
        let path = dir.path().join("recovery.json");
        let start = Instant::now();
        let mut written = false;
        let mut revision = 0;
        while start.elapsed() < Duration::from_secs(3) {
            revision += 1;
            journal.put(
                1,
                Draft {
                    name: "index.html".into(),
                    path: None,
                    source: format!("Draft {revision} 🌊").into(),
                    saved: "original".into(),
                },
            );
            written |= path.is_file();
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(written, "Continuous input starved the recovery write");
        assert_eq!(journal.mailbox.lock().unwrap().drafts.len(), 1);
        journal.flush().unwrap();
        let drafts: Vec<Draft> = serde_json::from_reader(fs::File::open(path).unwrap()).unwrap();
        assert_eq!(drafts[0].source.text(), format!("Draft {revision} 🌊"));
    }
}
