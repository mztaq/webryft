//! Four bounded background openers. Results contain owned handles, never asset
//! payloads or COM objects. Chromium reads the agile stream off the UI thread.
use super::*;
use std::{
    collections::VecDeque,
    fs::File,
    io,
    path::PathBuf,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};
pub(super) type Reply = (u64, io::Result<(File, &'static str)>);
pub(super) type Request = (u64, u64, PathBuf, String);
pub(super) const MAX_PENDING: usize = 4096;
#[derive(Default)]
struct Queue {
    requests: VecDeque<Request>,
    closed: bool,
}
pub(super) struct Pool {
    queue: Arc<(Mutex<Queue>, Condvar)>,
    pub generation: Arc<AtomicU64>,
}
impl Pool {
    pub fn new(
        events: Sender<Event>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> io::Result<(Self, Receiver<Reply>)> {
        let (completed, replies) = mpsc::sync_channel(64);
        let generation = Arc::new(AtomicU64::new(0));
        let pool = Self {
            queue: Arc::new((Mutex::new(Queue::default()), Condvar::new())),
            generation,
        };
        for index in 0..4 {
            let (queue, completed, generation, events, wake) = (
                pool.queue.clone(),
                completed.clone(),
                pool.generation.clone(),
                events.clone(),
                wake.clone(),
            );
            std::thread::Builder::new()
                .name(format!("webryft-assets-{index}"))
                .spawn(move || {
                    loop {
                        let (id, epoch, root, url) = {
                            let (state, available) = &*queue;
                            let mut state = state.lock().unwrap();
                            while state.requests.is_empty() && !state.closed {
                                state = available.wait(state).unwrap();
                            }
                            if state.closed {
                                break;
                            }
                            state.requests.pop_front().unwrap()
                        };
                        if generation.load(Ordering::Acquire) != epoch {
                            continue;
                        }
                        let result = open(&root, &url);
                        if generation.load(Ordering::Acquire) != epoch {
                            continue;
                        }
                        if completed.send((id, result)).is_err() {
                            break;
                        }
                        let _ = events.send(Event::AssetsReady);
                        wake();
                    }
                })?;
        }
        Ok((pool, replies))
    }
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.queue.0.lock().unwrap().requests.clear();
    }
    pub fn submit(
        &self,
        id: u64,
        root: PathBuf,
        url: String,
    ) -> Result<(), mpsc::TrySendError<Request>> {
        let request = (id, self.generation.load(Ordering::Acquire), root, url);
        let mut state = self.queue.0.lock().unwrap();
        if state.closed {
            return Err(mpsc::TrySendError::Disconnected(request));
        }
        if state.requests.len() >= MAX_PENDING {
            return Err(mpsc::TrySendError::Full(request));
        }
        state.requests.push_back(request);
        drop(state);
        self.queue.1.notify_one();
        Ok(())
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        let mut state = self.queue.0.lock().unwrap();
        state.closed = true;
        state.requests.clear();
        drop(state);
        self.queue.1.notify_all();
    }
}
fn open(root: &std::path::Path, url: &str) -> io::Result<(File, &'static str)> {
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows::Win32::Storage::FileSystem::{FILE_NAME_NORMALIZED, GetFinalPathNameByHandleW};
    let path = crate::assets::resolve(root, url)?;
    let file = File::open(&path)?;
    let mut final_path = vec![0u16; 32768];
    // Validate the opened handle too: a raced junction/symlink replacement
    // must not reopen a path outside the canonical root. The stream owns this
    // same handle, so it never resolves an unvalidated path a second time.
    let length = unsafe {
        GetFinalPathNameByHandleW(
            windows::Win32::Foundation::HANDLE(file.as_raw_handle()),
            &mut final_path,
            FILE_NAME_NORMALIZED,
        )
    } as usize;
    if length == 0 || length >= final_path.len() {
        return Err(io::Error::last_os_error());
    }
    final_path.truncate(length);
    let final_path = PathBuf::from(std::ffi::OsString::from_wide(&final_path));
    let metadata = file.metadata()?;
    if !final_path.starts_with(root.canonicalize()?)
        || !metadata.is_file()
        || metadata.len() > 128 * 1024 * 1024
    {
        return Err(io::Error::other(
            "Opened asset is outside the project or exceeds its limit",
        ));
    }
    Ok((file, crate::assets::mime(&path)))
}
