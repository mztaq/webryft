//! Application commands and document lifecycle; rendering lives in `workspace`.
use crate::recovery::{Draft, Recovery};
use crate::session::{self, Session};
use rune::{CloseResponse, FileDialogOptions, Key, KeyEvent, TextEdit, Tx, Waker};
use std::cell::RefCell;
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc,
};
use websmith_core::text::{Snapshot, Text};
use websmith_core::{local, saving};
use websmith_ui::formats::{self, FORMATS};

pub fn filename(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub struct Document {
    pub revision: std::cell::Cell<u64>,
    pub id: u64,
    pub name: String,
    pub edit: TextEdit,
    pub saved: Text,
    pub clean: Text,
    snapshot: RefCell<Snapshot>,
    pub path: Option<PathBuf>,
    pub saving: bool,
}

impl Document {
    pub fn snapshot(&self) -> Snapshot {
        let mut latest = self.snapshot.borrow_mut();
        *latest = latest.reconcile(&self.edit.text);
        latest.clone()
    }
    pub fn dirty(&self) -> bool {
        self.path.is_none() || self.edit.text != self.clean
    }
    pub fn language(&self) -> &'static str {
        formats::for_filename(&self.name).map_or("Plain text", |f| f.name)
    }
}

#[derive(Clone, Copy)]
pub enum CloseIntent {
    Tab(u64),
    Window,
}

enum Reply {
    Site(PathBuf, io::Result<()>),
    Open(PathBuf, io::Result<String>),
    Browse(u64, PathBuf, io::Result<Vec<local::Entry>>),
    Saved(u64, PathBuf, Text, Text, io::Result<()>),
    Preference(io::Result<()>),
}

pub struct State {
    pub(crate) transformations: rune::Latest<crate::formatting::Formatted>,
    pub performance: Option<crate::performance::Performance>,
    pub presence: crate::discord::Presence,
    pub settings: bool,
    pub insertion: crate::insertion::InsertDialog,
    presence_status: crate::discord::Status,
    pub capture: Option<crate::capture::Capture>,
    pub preview: crate::preview::Preview,
    pub docs: Vec<Document>,
    pub active: usize,
    pub home: bool,
    pub all: bool,
    pub query: TextEdit,
    pub palette_query: TextEdit,
    pub palette: bool,
    pub menu: Option<String>,
    pub context: Option<rune::PointerPress>,
    pub tools: crate::authoring::ToolPanel,
    pub folder: Option<PathBuf>,
    pub project_root: Option<PathBuf>,
    pub entries: Vec<local::Entry>,
    pub status: String,
    pub error: bool,
    pub left: bool,
    pub right: bool,
    pub left_ratio: f32,
    pub right_ratio: f32,
    pub wrap: bool,
    pub session: Session,
    pub closing: Option<CloseIntent>,
    next_id: u64,
    browse_request: u64,
    sender: mpsc::Sender<Reply>,
    receiver: mpsc::Receiver<Reply>,
    waker: Option<Waker>,
    preference_generation: std::sync::Arc<std::sync::atomic::AtomicU64>,
    preference_writer: std::sync::Arc<std::sync::Mutex<()>>,
    persistent: bool,
    auto_close: bool,
    awaiting_save_dialog: bool,
    recovery: Option<Recovery>,
}

impl Default for State {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            transformations: rune::Latest::default(),
            performance: None,
            presence: crate::discord::Presence::default(),
            settings: false,
            insertion: Default::default(),
            presence_status: crate::discord::Status::Waiting,
            capture: None,
            preview: crate::preview::Preview::default(),
            docs: Vec::new(),
            active: 0,
            home: true,
            all: false,
            query: TextEdit::new(""),
            palette_query: TextEdit::new(""),
            palette: false,
            menu: None,
            context: None,
            tools: crate::authoring::ToolPanel::Insert,
            folder: None,
            project_root: None,
            entries: Vec::new(),
            status: "Ready".into(),
            error: false,
            left: true,
            right: true,
            left_ratio: 0.19,
            right_ratio: 0.76,
            wrap: false,
            session: Session::default(),
            closing: None,
            next_id: 0,
            browse_request: 0,
            sender,
            receiver,
            waker: None,
            preference_generation: Default::default(),
            preference_writer: Default::default(),
            persistent: false,
            auto_close: false,
            awaiting_save_dialog: false,
            recovery: None,
        }
    }
}

impl State {
    pub fn preview_waker(&self) -> Option<Waker> {
        self.waker.clone()
    }
    pub fn init() -> Self {
        let mut state = Self::init_session();
        state.performance = crate::performance::Performance::from_args();
        state.capture = crate::capture::Capture::from_args();
        let args: Vec<_> = std::env::args().collect();
        if state.performance.is_some() && args.iter().any(|arg| arg == "--profile-word-wrap") {
            state.wrap = true;
        }
        state.session.exam_mode |= args.iter().any(|a| a == "--exam");
        state.preview.select_on_load = args
            .windows(2)
            .find(|a| a[0] == "--select-element")
            .map(|a| a[1].clone());
        if let Some(pair) = args.windows(2).find(|a| a[0] == "--view")
            && let Some(mode) = crate::preview::Mode::ALL
                .into_iter()
                .find(|m| m.name().eq_ignore_ascii_case(&pair[1]))
        {
            state.preview.mode = mode;
        }
        state
    }
    fn init_session() -> Self {
        if std::env::args().any(|a| {
            matches!(
                a.as_str(),
                "--snap" | "--tree" | "--isolated" | "--profile-views"
            )
        }) {
            Self::default()
        } else {
            let mut state = Self {
                session: session::load(),
                persistent: true,
                ..Self::default()
            };
            if let Some(directory) = session::directory() {
                match Recovery::start(directory) {
                    Ok((journal, drafts)) => {
                        let count = drafts.len();
                        for draft in drafts {
                            state.add(draft.name, draft.source.text().to_string(), draft.path);
                            if let Some(doc) = state.docs.last_mut() {
                                doc.clean = draft.saved.clone();
                                doc.saved = draft.saved;
                            }
                        }
                        state.recovery = Some(journal);
                        for doc in &state.docs {
                            state.checkpoint(doc.id);
                        }
                        if count > 0 {
                            state.notice(format!("Recovered {count} unsaved documents"), false);
                        }
                    }
                    Err(error) => state.notice(format!("Recovery unavailable: {error}"), true),
                }
            }
            state
        }
    }
    pub fn setup(&mut self, waker: Waker) {
        self.transformations.set_waker(waker.clone());
        if let Some(journal) = &self.recovery {
            journal.set_waker(waker.clone());
        }
        // Isolated/headless/capture windows never advertise test files to Discord.
        if self.persistent
            && let Err(error) = self.presence.start(waker.clone())
        {
            self.notice(
                format!("Discord integration could not start: {error}"),
                true,
            );
        }
        self.waker = Some(waker);
        // Launch I/O only after replies can wake the native event loop.
        let args: Vec<_> = std::env::args().collect();
        if let Some(pair) = args.windows(2).find(|a| a[0] == "--project") {
            match PathBuf::from(&pair[1]).canonicalize() {
                Ok(path) if path.is_dir() => self.browse(path, true),
                _ => self.notice("Project folder does not exist", true),
            }
        }
        if let Some(pair) = args.windows(2).find(|a| a[0] == "--open") {
            match PathBuf::from(&pair[1]).canonicalize() {
                Ok(path) => {
                    if self.project_root.is_none() {
                        self.project_root = path.parent().map(Path::to_owned);
                    }
                    self.open(path);
                }
                Err(e) => self.notice(format!("Open failed: {e}"), true),
            }
        }
    }

    pub fn checkpoint(&self, id: u64) {
        if let Some(journal) = &self.recovery
            && let Some(doc) = self.docs.iter().find(|d| d.id == id)
        {
            if doc.dirty() {
                journal.put(
                    id,
                    Draft {
                        name: doc.name.clone(),
                        path: doc.path.clone(),
                        source: doc.snapshot(),
                        saved: doc.saved.clone(),
                    },
                );
            } else {
                journal.remove(id);
            }
        }
    }

    pub fn checkpoint_active(&self) {
        if let Some(doc) = self.docs.get(self.active) {
            self.checkpoint(doc.id);
        }
    }

    pub fn flush_recovery(&mut self, _: &mut Tx) {
        if let Some(journal) = &self.recovery
            && let Err(error) = journal.flush()
        {
            self.notice(format!("Recovery flush failed: {error}"), true);
        }
    }
    pub fn sync_presence(&self) {
        self.presence
            .update(crate::discord::Snapshot::from_state(self));
    }
    pub fn shutdown(&mut self, tx: &mut Tx) {
        if std::env::var_os("WEBRYFT_TRACE_CLOSE").is_some() {
            eprintln!("Webryft shutdown started");
        }
        crate::performance::finish_idle();
        self.transformations.cancel();
        self.presence.shutdown();
        self.flush_recovery(tx);
        if std::env::var_os("WEBRYFT_TRACE_CLOSE").is_some() {
            eprintln!("Webryft shutdown finished");
        }
    }

    pub fn discard_and_exit(&mut self, tx: &mut Tx) {
        if let Some(journal) = &self.recovery {
            journal.clear();
            if let Err(error) = journal.flush() {
                self.notice(format!("Discard failed: {error}"), true);
                return;
            }
        }
        self.closing = None;
        tx.close_window();
    }

    fn work(&self, task: impl FnOnce() -> Reply + Send + 'static) -> io::Result<()> {
        let sender = self.sender.clone();
        let waker = self.waker.clone();
        rune::task::spawn("webryft-io", move || {
            let _ = sender.send(task());
            if let Some(waker) = waker {
                waker();
            }
        })
    }

    pub fn notice(&mut self, message: impl Into<String>, error: bool) {
        self.status = message.into();
        self.error = error;
    }

    pub fn persist_preferences(&self) {
        if !self.persistent {
            return;
        }
        let snapshot = serde_json::to_vec(&self.session);
        let generation = self.preference_generation.clone();
        let revision = generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let writer = self.preference_writer.clone();
        let result = self.work(move || {
            Reply::Preference(snapshot.map_err(io::Error::other).and_then(|s| {
                let session: Session = serde_json::from_slice(&s)?;
                let _guard = writer.lock().map_err(|e| io::Error::other(e.to_string()))?;
                if generation.load(std::sync::atomic::Ordering::SeqCst) != revision {
                    return Ok(());
                }
                session::store(&session)
            }))
        });
        if let Err(error) = result {
            let _ = self.sender.send(Reply::Preference(Err(error)));
            if let Some(wake) = &self.waker {
                wake();
            }
        }
    }

    pub fn add(&mut self, name: String, source: String, path: Option<PathBuf>) {
        self.next_id += 1;
        let source: Text = source.into();
        self.docs.push(Document {
            revision: std::cell::Cell::new(0),
            id: self.next_id,
            name,
            edit: TextEdit::new(source.to_string()),
            snapshot: RefCell::new(Snapshot::new(source.clone())),
            clean: source.clone(),
            saved: source,
            path,
            saving: false,
        });
        self.active = self.docs.len() - 1;
        self.home = false;
        self.notice("Ready", false);
        self.checkpoint_active();
    }

    pub fn create(&mut self, index: usize) {
        if let Some(format) = FORMATS.get(index) {
            self.add(
                formats::untitled(format, self.next_id as usize + 1),
                format.starter.into(),
                None,
            );
        }
    }

    pub fn open(&mut self, path: PathBuf) {
        self.notice("Opening file…", false);
        let result = self.work(move || {
            let path = path.canonicalize().unwrap_or(path);
            let result = std::fs::metadata(&path).and_then(|m| {
                if m.len() > 16 * 1024 * 1024 {
                    Err(io::Error::other(
                        "Files larger than 16 MiB are not supported yet",
                    ))
                } else {
                    local::read_text(&path)
                }
            });
            Reply::Open(path, result)
        });
        if let Err(error) = result {
            self.notice(format!("Open failed: {error}"), true);
        }
    }

    pub fn browse(&mut self, path: PathBuf, project: bool) {
        if project {
            self.project_root = Some(path.clone());
        }
        self.browse_request += 1;
        let request = self.browse_request;
        self.notice("Reading folder…", false);
        let result = self.work(move || {
            let path = path.canonicalize().unwrap_or(path);
            let result = local::entries(&path);
            Reply::Browse(request, path, result)
        });
        if let Err(error) = result {
            self.notice(format!("Folder failed: {error}"), true);
        }
    }

    pub fn open_file(&mut self, tx: &mut Tx) {
        tx.open_file(
            FileDialogOptions {
                title: "Open file — Webryft".into(),
                directory: self.folder.clone(),
                ..Default::default()
            },
            |s: &mut Self, result, _| match result {
                Ok(Some(path)) => s.open(path),
                Ok(None) => {}
                Err(e) => s.notice(e.to_string(), true),
            },
        );
    }

    pub fn open_project(&mut self, tx: &mut Tx) {
        tx.open_folder(
            FileDialogOptions {
                title: "Open project — Webryft".into(),
                directory: self.folder.clone(),
                ..Default::default()
            },
            |s: &mut Self, result, _| match result {
                Ok(Some(path)) => s.browse(path, true),
                Ok(None) => {}
                Err(e) => s.notice(e.to_string(), true),
            },
        );
    }

    pub fn new_project(&mut self, tx: &mut Tx) {
        tx.open_folder(
            FileDialogOptions {
                title: "Choose an empty folder for your website".into(),
                ..Default::default()
            },
            |s: &mut Self, answer, _| match answer {
                Ok(Some(path)) => {
                    let result = s.work(move || {
                        let result = local::create_static_site(&path);
                        Reply::Site(path, result)
                    });
                    if let Err(error) = result {
                        s.notice(format!("Create project failed: {error}"), true);
                    }
                }
                Ok(None) => {}
                Err(error) => s.notice(error.to_string(), true),
            },
        );
    }

    pub fn save(&mut self, save_as: bool, tx: &mut Tx) {
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        if doc.saving || self.awaiting_save_dialog {
            return;
        }
        if !save_as && let Some(path) = doc.path.clone() {
            self.save_to(doc.id, path);
            return;
        }
        let id = doc.id;
        self.awaiting_save_dialog = true;
        tx.save_file(
            FileDialogOptions {
                title: "Save As — Webryft".into(),
                directory: self.folder.clone(),
                file_name: Some(doc.name.clone()),
                ..Default::default()
            },
            move |s: &mut Self, result, _| {
                s.awaiting_save_dialog = false;
                match result {
                    Ok(Some(path)) => s.save_to(id, path),
                    Ok(None) => {
                        s.auto_close = false;
                    }
                    Err(e) => {
                        s.auto_close = false;
                        s.notice(e.to_string(), true);
                    }
                }
            },
        );
    }

    pub fn save_to(&mut self, id: u64, path: PathBuf) {
        let path = path.canonicalize().unwrap_or(path);
        if self
            .docs
            .iter()
            .any(|d| d.id != id && d.path.as_ref() == Some(&path))
        {
            self.notice("That file is open in another tab", true);
            self.auto_close = false;
            return;
        }
        let Some(doc) = self.docs.iter_mut().find(|d| d.id == id) else {
            return;
        };
        if doc.saving {
            return;
        }
        doc.saving = true;
        let saved = doc.saved.clone();
        let snapshot = doc.snapshot();
        let expected = (doc.path.as_ref() == Some(&path)).then(|| doc.saved.clone());
        self.notice("Saving…", false);
        let result = self.work(move || {
            let editor_snapshot = snapshot.text();
            let source: Text = saving::source_for_save(&saved, &editor_snapshot).into();
            let result = saving::save(&path, &source, expected.as_deref());
            Reply::Saved(id, path, source, editor_snapshot, result)
        });
        if let Err(error) = result {
            if let Some(doc) = self.docs.iter_mut().find(|d| d.id == id) {
                doc.saving = false;
            }
            self.notice(format!("Save failed: {error}"), true);
            self.auto_close = false;
        }
    }

    pub fn save_and_close(&mut self, tx: &mut Tx) {
        self.auto_close = true;
        if self.awaiting_save_dialog || self.docs.iter().any(|d| d.saving) {
            return;
        }
        match self.closing {
            Some(CloseIntent::Tab(id)) => {
                if let Some(i) = self.docs.iter().position(|d| d.id == id) {
                    if self.docs[i].dirty() {
                        self.active = i;
                        self.save(false, tx);
                    } else {
                        self.auto_close = false;
                        self.remove(id);
                    }
                }
            }
            Some(CloseIntent::Window) => {
                if let Some(i) = self.docs.iter().position(|d| d.dirty()) {
                    self.active = i;
                    self.save(false, tx);
                } else {
                    self.auto_close = false;
                    self.closing = None;
                    tx.close_window();
                }
            }
            None => self.auto_close = false,
        }
    }

    pub fn request_close(&mut self, intent: CloseIntent) {
        self.insertion.cancel();
        self.settings = false;
        self.palette = false;
        self.menu = None;
        let needs_confirmation = match intent {
            CloseIntent::Tab(id) => self
                .docs
                .iter()
                .any(|d| d.id == id && (d.dirty() || d.saving)),
            CloseIntent::Window => self.docs.iter().any(|d| d.dirty() || d.saving),
        };
        if needs_confirmation {
            self.closing = Some(intent);
        } else if let CloseIntent::Tab(id) = intent {
            self.remove(id);
        }
    }

    pub fn cancel_close(&mut self) {
        self.closing = None;
        self.auto_close = false;
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(journal) = &self.recovery {
            journal.remove(id);
        }
        if let Some(index) = self.docs.iter().position(|d| d.id == id) {
            self.docs.remove(index);
            if index < self.active {
                self.active -= 1;
            }
            self.active = self.active.min(self.docs.len().saturating_sub(1));
            if self.docs.is_empty() {
                self.home = true;
            }
        }
        self.closing = None;
    }

    pub fn close_window(&mut self, _: &mut Tx) -> CloseResponse {
        self.request_close(CloseIntent::Window);
        if std::env::var_os("WEBRYFT_TRACE_CLOSE").is_some() {
            eprintln!(
                "Webryft close requested: deferred={}, dirty={}, saving={}",
                self.closing.is_some(),
                self.docs.iter().filter(|d| d.dirty()).count(),
                self.docs.iter().filter(|d| d.saving).count()
            );
        }
        if self.closing.is_some() {
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let capture_changed = self.poll_capture(now, tx);
        let formatted = self.poll_formatting(tx);
        let mut changed = self.poll_preview(now, tx) || capture_changed || formatted;
        changed |= self.poll_performance(now, tx);
        if let Some(journal) = &self.recovery
            && let Some(error) = journal.error()
        {
            self.notice(format!("Recovery failed: {error}"), true);
            changed = true;
        }
        while let Ok(reply) = self.receiver.try_recv() {
            changed = true;
            match reply {
                Reply::Site(path, Ok(())) => {
                    self.browse(path.clone(), true);
                    self.open(path.join("index.html"));
                }
                Reply::Site(_, Err(error)) => {
                    self.notice(format!("Create project failed: {error}"), true)
                }
                Reply::Open(path, Ok(source)) => {
                    if let Some(i) = self
                        .docs
                        .iter()
                        .position(|d| d.path.as_ref() == Some(&path))
                    {
                        self.active = i;
                        self.home = false;
                    } else {
                        self.add(filename(&path), source, Some(path.clone()));
                        // TextEdit's field default is an end-of-value caret.
                        // A newly opened document starts at the first line;
                        // existing tabs above retain their selection and scroll.
                        self.docs[self.active].edit.anchor = 0;
                        self.docs[self.active].edit.focus = 0;
                    }
                    session::remember(&mut self.session.recent_files, path);
                    self.persist_preferences();
                    self.notice("File opened", false);
                }
                Reply::Open(_, Err(e)) => self.notice(format!("Open failed: {e}"), true),
                Reply::Browse(request, path, result) if request == self.browse_request => {
                    match result {
                        Ok(entries) => {
                            self.entries = entries;
                            self.folder = Some(path.clone());
                            if self.project_root.as_ref().is_some_and(|root| {
                                root.canonicalize().unwrap_or(root.clone()) == path
                            }) {
                                self.project_root = Some(path.clone());
                                session::remember(&mut self.session.recent_projects, path);
                                self.persist_preferences();
                            }
                            self.notice("", false);
                        }
                        Err(e) => self.notice(format!("Folder failed: {e}"), true),
                    }
                }
                Reply::Browse(..) => {}
                Reply::Saved(id, path, source, editor_snapshot, result) => {
                    if let Some(doc) = self.docs.iter_mut().find(|d| d.id == id) {
                        doc.saving = false;
                        match result {
                            Ok(()) => {
                                // Keep edits made while the write was in flight. Only the exact
                                // snapshot written to disk becomes the clean baseline.
                                doc.clean = editor_snapshot;
                                doc.saved = source;
                                doc.name = filename(&path);
                                doc.path = Some(path.clone());
                                session::remember(&mut self.session.recent_files, path);
                                self.persist_preferences();
                                self.notice("Saved", false);
                            }
                            Err(e) => {
                                self.auto_close = false;
                                self.notice(format!("Save failed: {e}"), true);
                            }
                        }
                    }
                    self.checkpoint(id);
                }
                Reply::Preference(Err(e)) => {
                    self.notice(format!("Preferences could not be saved: {e}"), true)
                }
                Reply::Preference(Ok(())) => {}
            }
        }
        if self.auto_close && !self.awaiting_save_dialog && !self.docs.iter().any(|d| d.saving) {
            self.save_and_close(tx);
            changed = true;
        }
        self.sync_presence();
        let status = self.presence.status();
        if self.presence_status != status {
            self.presence_status = status;
            changed = true;
        }
        changed
    }

    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.insertion.is_open() {
            if event.key == Key::Escape {
                self.insertion.cancel();
                return true;
            }
            // Dialog inputs own editing shortcuts; workspace commands must not
            // change the source or insertion target behind the modal.
            return matches!(&event.key, Key::Command(c) if !matches!(c.to_ascii_lowercase(), 'a' | 'c' | 'v' | 'x' | 'z' | 'y'));
        }
        if event.key == Key::Escape {
            if self.palette {
                self.palette = false;
                return true;
            }
            if self.closing.is_some() {
                self.closing = None;
                return true;
            }
            if self.settings {
                self.settings = false;
                return true;
            }
        }
        if self.closing.is_some() {
            return false;
        }
        if self.palette
            && event.key == Key::Enter
            && (tx.focused().is_none() || tx.focus_within("palette-input"))
        {
            let query = self.palette_query.text.to_lowercase();
            if let Some(command) = crate::commands::COMMANDS
                .iter()
                .find(|c| c.title.to_lowercase().contains(&query))
            {
                crate::commands::execute(self, command.action, tx);
            }
            return true;
        }
        if self.palette && !event.is_command('p') {
            return false;
        }
        if matches!(&event.key, Key::Text(key) if key.eq_ignore_ascii_case("f"))
            && event.mods.alt
            && event.mods.shift
        {
            self.format_code(tx);
        } else if event.is_command(',') {
            self.settings = true;
        } else if event.is_command('n') {
            self.create(0);
        } else if event.is_command('o') {
            if event.mods.shift {
                self.open_project(tx);
            } else {
                self.open_file(tx);
            }
        } else if event.is_command('s') {
            self.save(event.mods.shift, tx);
        } else if event.is_command('w') {
            if let Some(doc) = self.docs.get(self.active) {
                self.request_close(CloseIntent::Tab(doc.id));
            }
        } else if event.is_command('p') {
            self.palette = !self.palette;
            self.palette_query = TextEdit::new("");
            tx.focus("palette-input", false);
        } else if event.is_command('b') {
            self.left = !self.left;
        } else if event.key == Key::Tab && event.mods.ctrl && !self.docs.is_empty() {
            let len = self.docs.len();
            self.active = (self.active + if event.mods.shift { len - 1 } else { 1 }) % len;
            self.home = false;
        } else {
            return false;
        }
        true
    }
}
