//! Coalesced source preparation. Only owned Rust data crosses this worker; all
//! WebView2 calls stay on Rune's STA. Results are fenced against the live buffer.
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, mpsc},
};
use websmith_html::Html;
pub struct Request {
    pub epoch: u64,
    pub document: u64,
    pub source: String,
    pub root: PathBuf,
    pub relative: PathBuf,
    pub overrides: BTreeMap<String, String>,
}
pub struct Prepared {
    pub epoch: u64,
    pub document: u64,
    pub model: Html,
    pub design: String,
    pub root: PathBuf,
    pub relative: PathBuf,
    pub overrides: BTreeMap<String, String>,
}
pub fn prepare(r: Request) -> Result<Prepared, String> {
    std::fs::create_dir_all(&r.root).map_err(|e| e.to_string())?;
    let model = Html::parse(&r.source);
    let design = model.preview();
    Ok(Prepared {
        epoch: r.epoch,
        document: r.document,
        model,
        design,
        root: r.root,
        relative: r.relative,
        overrides: r.overrides,
    })
}
pub struct Worker {
    sender: mpsc::Sender<Request>,
    pub results: mpsc::Receiver<Result<Prepared, String>>,
}
impl Worker {
    pub fn new(wake: Arc<dyn Fn() + Send + Sync>) -> Result<Self, String> {
        let (sender, requests) = mpsc::channel::<Request>();
        let (completed, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("webryft-source-sync".into())
            .spawn(move || {
                while let Ok(mut request) = requests.recv() {
                    while let Ok(newer) = requests.try_recv() {
                        request = newer;
                    }
                    let result = prepare(request);
                    if completed.send(result).is_err() {
                        break;
                    }
                    wake();
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { sender, results })
    }
    pub fn submit(&self, request: Request) -> Result<(), String> {
        self.sender.send(request).map_err(|e| e.to_string())
    }
}
