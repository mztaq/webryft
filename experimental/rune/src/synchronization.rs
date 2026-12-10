//! Coalesced source preparation. Only owned Rust data crosses this worker; all
//! WebView2 calls stay on Rune's STA. Results are fenced against the live buffer.
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};
use websmith_core::text::{Snapshot, Text};
use websmith_html::Html;
use websmith_renderer::Semantics;
pub struct Request {
    pub epoch: u64,
    pub document: u64,
    pub source: Snapshot,
    pub root: PathBuf,
    pub relative: PathBuf,
    pub overrides: BTreeMap<String, Snapshot>,
}
#[derive(Clone)]
pub struct Prepared {
    pub epoch: u64,
    pub document: u64,
    pub model: Arc<Html>,
    pub semantics: Arc<Semantics>,
    pub design: Text,
    pub root: PathBuf,
    pub relative: PathBuf,
    pub overrides: BTreeMap<String, Text>,
}
pub fn prepare(r: Request) -> Result<Prepared, String> {
    prepare_cached(r, None)
}
fn prepare_cached(r: Request, cached: Option<&Prepared>) -> Result<Prepared, String> {
    std::fs::create_dir_all(&r.root).map_err(|e| e.to_string())?;
    let source = r.source.text();
    let cached = cached.filter(|old| old.document == r.document);
    let unchanged = cached.filter(|old| old.model.source == source);
    let model = if let Some(old) = unchanged {
        old.model.clone()
    } else {
        Arc::new(cached.map_or_else(
            || Html::parse_shared(source.clone()),
            |old| old.model.reparse(source.clone()),
        ))
    };
    let design = unchanged.map_or_else(|| model.preview().into(), |old| old.design.clone());
    // Proven data-only edits cannot change base/meta/script navigation policy.
    let semantics = if unchanged.is_some() || model.change.is_some() {
        cached
            .expect("incremental model has a predecessor")
            .semantics
            .clone()
    } else {
        Arc::new(Semantics::new(&model.source))
    };
    Ok(Prepared {
        epoch: r.epoch,
        document: r.document,
        model,
        semantics,
        design,
        root: r.root,
        relative: r.relative,
        overrides: r
            .overrides
            .into_iter()
            .map(|(url, snapshot)| (url, snapshot.text()))
            .collect(),
    })
}
#[derive(Default)]
struct Mailbox {
    pending: Option<Request>,
    completed: Option<Result<Prepared, String>>,
}
pub struct Worker {
    sender: mpsc::SyncSender<()>,
    mailbox: Arc<Mutex<Mailbox>>,
}
impl Worker {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let (sender, requests) = mpsc::sync_channel(1);
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let shared = mailbox.clone();
        std::thread::Builder::new()
            .name("webryft-source-sync".into())
            .spawn(move || {
                let mut cached = None;
                while requests.recv().is_ok() {
                    let request = shared.lock().unwrap().pending.take();
                    let Some(request) = request else { continue };
                    let result = prepare_cached(request, cached.as_ref());
                    if let Ok(prepared) = &result {
                        cached = Some(prepared.clone());
                    }
                    // Present monotonic progress even when typing outpaces parsing.
                    // This never writes the editor; source edits keep exact-buffer fences.
                    shared.lock().unwrap().completed = Some(result);
                    wake();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { sender, mailbox })
    }
    pub fn submit(&self, request: Request) -> Result<(), String> {
        {
            let mut slot = self.mailbox.lock().unwrap();
            slot.pending = Some(request);
        }
        match self.sender.try_send(()) {
            Ok(()) | Err(mpsc::TrySendError::Full(())) => Ok(()),
            Err(mpsc::TrySendError::Disconnected(())) => Err("Source worker stopped".into()),
        }
    }
    pub fn take(&self) -> Option<Result<Prepared, String>> {
        self.mailbox.lock().unwrap().completed.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn request(epoch: u64, source: &str) -> Request {
        Request {
            epoch,
            document: 1,
            source: Snapshot::new(source.into()),
            root: std::env::temp_dir(),
            relative: "index.html".into(),
            overrides: BTreeMap::new(),
        }
    }
    #[test]
    fn newer_typing_keeps_completed_progress_available_to_the_ui() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (arrived, ready) = mpsc::sync_channel(1);
        let (release, wait) = mpsc::sync_channel(1);
        let wait = Mutex::new(wait);
        let first = AtomicBool::new(true);
        let worker = Worker::new(Arc::new(move || {
            if first.swap(false, Ordering::SeqCst) {
                arrived.send(()).unwrap();
                wait.lock()
                    .unwrap()
                    .recv_timeout(std::time::Duration::from_secs(10))
                    .unwrap();
            }
        }))
        .unwrap();
        worker.submit(request(0, "<p>First</p>")).unwrap();
        ready
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        worker.submit(request(1, "<p>Latest</p>")).unwrap();
        let progress = worker
            .take()
            .expect("New typing discarded a completed preview")
            .unwrap();
        assert_eq!(progress.epoch, 0);
        assert_eq!(progress.model.source, "<p>First</p>");
        release.send(()).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(result) = worker.take() {
                let result = result.unwrap();
                assert_eq!(result.epoch, 1);
                assert_eq!(result.model.source, "<p>Latest</p>");
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    #[test]
    fn preparation_reuses_unchanged_html_and_incremental_navigation_signatures() {
        let first = prepare(request(0, "<meta charset='utf-8'><p>before</p>")).unwrap();
        let css = prepare_cached(request(1, &first.model.source), Some(&first)).unwrap();
        assert!(Arc::ptr_eq(&first.model, &css.model));
        assert_eq!(first.design.identity(), css.design.identity());
        let text =
            prepare_cached(request(2, "<meta charset='utf-8'><p>after</p>"), Some(&css)).unwrap();
        assert!(text.model.change.is_some());
        assert!(Arc::ptr_eq(&first.semantics, &text.semantics));
        let meta = prepare_cached(
            request(3, "<meta charset='ascii'><p>after</p>"),
            Some(&text),
        )
        .unwrap();
        assert!(!Arc::ptr_eq(&text.semantics, &meta.semantics));
    }
    #[test]
    fn worker_coalesces_rapid_submissions_to_the_latest_revision() {
        let worker = Worker::new(Arc::new(|| {})).unwrap();
        for epoch in 0..500 {
            worker
                .submit(request(epoch, &format!("<p>{epoch}</p>")))
                .unwrap();
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut previous = None;
        loop {
            if let Some(result) = worker.take() {
                let result = result.unwrap();
                assert!(previous.is_none_or(|old| result.epoch > old));
                assert_eq!(result.model.source, format!("<p>{}</p>", result.epoch));
                previous = Some(result.epoch);
                if result.epoch == 499 {
                    break;
                }
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
