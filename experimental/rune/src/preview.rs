//! Native website canvas and revision-fenced source synchronization.
#[cfg(test)]
mod tests;
use crate::{session, state::State};
use rune::{TextEdit, Tx};
use std::{collections::BTreeMap, sync::mpsc, time::Duration};
use websmith_html::{Html, Patch};
use websmith_renderer::{Event, Host, Page};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Code,
    Design,
    Split,
    Live,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Code, Self::Design, Self::Split, Self::Live];
    pub fn name(self) -> &'static str {
        match self {
            Self::Code => "Code",
            Self::Design => "Design",
            Self::Split => "Split",
            Self::Live => "Live",
        }
    }
}

pub struct Preview {
    editing: bool,
    pending_mode: Option<Mode>,
    worker: Option<crate::synchronization::Worker>,
    edit_epoch: u64,
    presented_epoch: u64,
    preparing: Option<(u64, u64)>,
    first_pending: Option<f64>,
    live_page: Option<Page>,
    live_started: bool,
    force_refresh: bool,
    form_selection: Option<usize>,
    text_baseline: String,
    attribute_baseline: String,
    css_baseline: String,
    pub select_on_load: Option<String>,
    root: Option<std::path::PathBuf>,
    anchor: Option<String>,
    visual_selection: bool,
    parent: Option<isize>,
    pub host: Option<Host>,
    pub snapshot: Option<rune::image::Image>,
    snapshots: [Option<(u64, rune::image::Image)>; 2],
    images: Option<rune::image::ImageCache>,
    sender: mpsc::Sender<Event>,
    receiver: mpsc::Receiver<Event>,
    pub mode: Mode,
    pub model: Option<std::sync::Arc<Html>>,
    pub selected: Option<usize>,
    pub computed: BTreeMap<String, String>,
    pub attribute: TextEdit,
    pub value: TextEdit,
    pub css_name: TextEdit,
    pub css_value: TextEdit,
    pub text: TextEdit,
    pub split: f32,
    pub bounds: [f32; 4],
    pub scale: f64,
    pub message: String,
    revision: u64,
    loaded: Option<u64>,
    document: u64,
    pending: Option<f64>,
    rendered_mode: Mode,
}
impl Default for Preview {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            editing: false,
            pending_mode: None,
            worker: None,
            edit_epoch: 0,
            presented_epoch: 0,
            preparing: None,
            first_pending: None,
            live_page: None,
            live_started: false,
            force_refresh: false,
            form_selection: None,
            text_baseline: String::new(),
            attribute_baseline: String::new(),
            css_baseline: String::new(),
            select_on_load: None,
            root: None,
            anchor: None,
            visual_selection: false,
            parent: None,
            host: None,
            snapshot: None,
            snapshots: [None, None],
            images: None,
            sender,
            receiver,
            mode: Mode::Code,
            model: None,
            selected: None,
            computed: BTreeMap::new(),
            attribute: TextEdit::new("class"),
            value: TextEdit::new(""),
            css_name: TextEdit::new("color"),
            css_value: TextEdit::new(""),
            text: TextEdit::new(""),
            split: 0.5,
            bounds: [0.0; 4],
            scale: 1.0,
            message: "WebView2 website canvas".into(),
            revision: 0,
            loaded: None,
            document: 0,
            pending: None,
            rendered_mode: Mode::Code,
        }
    }
}

impl Preview {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    fn refresh_fields(
        &mut self,
        id: usize,
        text: String,
        attribute: String,
        computed: BTreeMap<String, String>,
        tx: &Tx,
    ) {
        let changed = self.form_selection != Some(id);
        let css = computed
            .get(&self.css_name.text)
            .cloned()
            .unwrap_or_default();
        sync_field(
            &mut self.text,
            &mut self.text_baseline,
            text,
            changed,
            tx.focus_within("element-text"),
        );
        sync_field(
            &mut self.value,
            &mut self.attribute_baseline,
            attribute,
            changed,
            tx.focus_within("attribute-value"),
        );
        sync_field(
            &mut self.css_value,
            &mut self.css_baseline,
            css,
            changed,
            tx.focus_within("css-value"),
        );
        self.computed = computed;
        self.form_selection = Some(id);
    }
    pub fn ready(&self) -> bool {
        self.loaded == Some(self.revision) && self.bounds[2] > 0.0 && self.bounds[3] > 0.0
    }
}

fn sync_field(
    edit: &mut TextEdit,
    baseline: &mut String,
    incoming: String,
    changed: bool,
    focused: bool,
) {
    if (changed || edit.text == *baseline && !focused) && edit.text != incoming {
        *edit = TextEdit::new(&incoming);
    }
    *baseline = incoming;
}

impl State {
    pub fn preview_index(&self) -> Option<usize> {
        let active = self.docs.get(self.active)?;
        if active.language() == "HTML" {
            Some(self.active)
        } else if active.language() == "CSS" {
            self.docs
                .iter()
                .position(|d| d.id == self.preview.document && d.language() == "HTML")
        } else {
            None
        }
    }
    pub fn set_mode(&mut self, mode: Mode, tx: &mut Tx) {
        if mode != Mode::Code && self.preview_index().is_none() {
            return;
        }
        self.preview.pending_mode = None;
        if mode != self.preview.mode
            && self.preview.editing
            && matches!(self.preview.mode, Mode::Design | Mode::Split)
            && let Some(host) = &self.preview.host
        {
            // Flush a browser draft before hiding its context. Ordinary warm
            // switches take the immediate path; only active text editing waits
            // for an asynchronous final text + committed acknowledgement.
            self.preview.pending_mode = Some(mode);
            if let Err(error) = host.commit_text(self.preview.revision) {
                self.preview.pending_mode = None;
                self.notice(error, true);
            }
            return;
        }
        self.preview.mode = mode;
        self.activate_preview();
        self.preview_visibility();
        tx.request_poll();
        tx.request_urgent_frame();
    }
    fn activate_preview(&mut self) {
        let mode_changed = self.preview.rendered_mode != self.preview.mode;
        if mode_changed {
            self.preview.snapshot = self.preview.snapshots
                [usize::from(self.preview.mode == Mode::Live)]
            .as_ref()
            .filter(|(rev, _)| *rev == self.preview.revision)
            .map(|(_, image)| image.clone());
            if self.preview.mode != Mode::Code
                && let Some(host) = &self.preview.host
                && let Err(e) = host.activate(self.preview.mode == Mode::Live)
            {
                self.notice(e, true);
            }
            self.preview.rendered_mode = self.preview.mode;
        }
        if self.preview.mode == Mode::Live
            && !self.preview.live_started
            && let (Some(host), Some(page)) = (&self.preview.host, &self.preview.live_page)
        {
            if let Err(e) = host.prepare(page.clone()) {
                self.notice(e, true);
            }
            self.preview.live_started = true;
        }
        if let Some(host) = &self.preview.host {
            self.preview.loaded = host
                .ready(self.preview.revision)
                .then_some(self.preview.revision);
            if mode_changed
                && matches!(self.preview.mode, Mode::Design | Mode::Split)
                && self.preview.loaded.is_some()
            {
                let _ = host.restore_selection(self.preview.revision);
            }
            if mode_changed
                && self.preview.snapshot.is_none()
                && self.preview.mode != Mode::Code
                && self.preview.loaded.is_some()
            {
                let _ = host.capture();
            }
        }
    }
    pub fn refresh_preview(&mut self, tx: &mut Tx) {
        self.preview.force_refresh = true;
        self.preview.edit_epoch += 1;
        self.preview.pending = Some(tx.clock());
        tx.request_poll();
    }
    fn scroll_anchor(&self, anchor: &str) {
        if let Some(host) = &self.preview.host
            && let Ok(anchor) = serde_json::to_string(anchor)
        {
            let _ = host.evaluate(
                0,
                &format!("document.getElementById({anchor})?.scrollIntoView()"),
            );
        }
    }
    pub fn attach_preview(&mut self, parent: isize) {
        self.preview.host = None;
        self.preview.parent = Some(parent);
    }
    fn start_preview(&mut self) {
        let Some(parent) = self.preview.parent else {
            return;
        };
        let Some(wake) = self.preview_waker() else {
            return;
        };
        let directory = session::directory()
            .unwrap_or_else(std::env::temp_dir)
            .join("WebView2");
        self.preview.images = Some(rune::image::ImageCache::new(wake.clone()));
        match Host::attach(parent, self.preview.sender.clone(), wake, &directory) {
            Ok(host) => self.preview.host = Some(host),
            Err(e) => self.notice(format!("WebView2: {e}"), true),
        }
    }
    pub fn source_changed(&mut self, tx: &mut Tx) {
        if let Some(doc) = self.docs.get(self.active) {
            doc.revision.set(
                doc.revision
                    .get()
                    .checked_add(1)
                    .expect("Document revision overflow"),
            );
        }
        self.preview.visual_selection = false;
        self.checkpoint_active();
        self.preview.edit_epoch += 1;
        let now = tx.clock();
        let first = *self.preview.first_pending.get_or_insert(now);
        let due = (now + 0.075).min(first + 0.150);
        self.preview.pending = Some(due);
        tx.wake_after_key(
            rune::WakeKey::new(0x5752594654505256),
            Duration::from_secs_f64((due - now).max(0.0)),
        );
    }
    pub fn select_element(&mut self, id: usize) {
        let Some(model) = &self.preview.model else {
            return;
        };
        let Some(node) = model.elements.get(id) else {
            return;
        };
        let changed = self.preview.selected != Some(id);
        self.preview.selected = Some(id);
        if changed {
            self.preview.value = TextEdit::new(
                node.attributes
                    .get(&self.preview.attribute.text)
                    .map(String::as_str)
                    .unwrap_or(""),
            );
        }
        if let Some(doc) = self.docs.iter_mut().find(|d| d.id == self.preview.document) {
            doc.edit.anchor = node.opening.start;
            doc.edit.focus = node.opening.end;
        }
        if let Some(host) = &self.preview.host {
            let _ = host.select(id, self.preview.revision);
        }
    }
    pub(crate) fn apply_visual_patch(&mut self, patch: Result<Patch, String>, tx: &mut Tx) {
        if self.preview.mode == Mode::Live {
            self.notice("Switch to Design or Split to edit source visually", true);
            return;
        }
        let result = patch.and_then(|patch| {
            let doc = self
                .docs
                .iter_mut()
                .find(|d| d.id == self.preview.document)
                .ok_or("The preview document was closed")?;
            let model = self
                .preview
                .model
                .as_ref()
                .ok_or("Preview has not loaded")?;
            if doc.id != self.preview.document || doc.edit.text != model.source {
                return Err("Source changed; wait for the preview to synchronize".into());
            }
            doc.edit.undo_group(|edit| {
                edit.anchor = patch.range.start;
                edit.focus = patch.range.end;
                edit.insert(&patch.replacement);
            });
            Ok(())
        });
        match result {
            Ok(()) => {
                if let Some(index) = self.docs.iter().position(|d| d.id == self.preview.document) {
                    self.active = index;
                }
                self.source_changed(tx);
                self.preview.visual_selection = true;
                self.notice("Visual edit applied to source", false);
            }
            Err(e) => self.notice(e, true),
        }
    }
    pub fn apply_attribute(&mut self, tx: &mut Tx) {
        let p = &self.preview;
        let patch = p
            .model
            .as_ref()
            .ok_or_else(|| "Preview is not ready".to_owned())
            .and_then(|m| {
                m.attribute(
                    p.selected.ok_or("Select an element")?,
                    &p.attribute.text,
                    &p.value.text,
                )
            });
        self.apply_visual_patch(patch, tx);
    }
    pub fn apply_css(&mut self, tx: &mut Tx) {
        if self.capture.is_some() {
            eprintln!(
                "Apply CSS {}: {}",
                self.preview.css_name.text, self.preview.css_value.text
            );
        }
        let p = &self.preview;
        let patch = p
            .model
            .as_ref()
            .ok_or_else(|| "Preview is not ready".to_owned())
            .and_then(|m| {
                let id = p.selected.ok_or("Select an element")?;
                let style = m.elements[id]
                    .attributes
                    .get("style")
                    .map(String::as_str)
                    .unwrap_or("");
                let style = websmith_css::set_property(style, &p.css_name.text, &p.css_value.text)?;
                m.attribute(id, "style", &style)
            });
        self.apply_visual_patch(patch, tx);
    }
    pub fn apply_text(&mut self, tx: &mut Tx) {
        let p = &self.preview;
        let patch = p
            .model
            .as_ref()
            .ok_or_else(|| "Preview is not ready".to_owned())
            .and_then(|m| m.text(p.selected.ok_or("Select an element")?, &p.text.text));
        self.apply_visual_patch(patch, tx);
    }
    pub fn preview_layout(&mut self, bounds: [f32; 4], scale: f64) {
        // The retained canvas has a zero-width slot in Code. Sending that to
        // Chromium forces large pages to reflow at one pixel while hidden.
        if self.preview.mode == Mode::Code {
            return;
        }
        self.preview.bounds = bounds;
        self.preview.scale = scale;
        self.preview_visibility();
    }
    pub fn preview_visibility(&self) {
        if let Some(host) = &self.preview.host {
            let visible = !self.home
                && self.preview.mode != Mode::Code
                && self.menu.is_none()
                && self.context.is_none()
                && !self.palette
                && !self.settings
                && !self.insertion.is_open()
                && self.closing.is_none()
                && self.preview_index().is_some();
            let _ = host.layout(self.preview.bounds, self.preview.scale, visible);
        }
    }
    pub fn poll_preview(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.preview_visibility();
        let mut changed = false;
        while let Ok(event) = self.preview.receiver.try_recv() {
            changed = true;
            match event {
                Event::AssetsReady => {
                    if let Some(host) = &self.preview.host
                        && let Err(e) = host.drain_resources()
                    {
                        self.notice(e, true);
                    }
                }
                Event::Script(_, _) => {}
                Event::Capture(revision, bytes) => {
                    if revision != self.preview.revision {
                        continue;
                    }
                    if let Some(images) = &self.preview.images {
                        let image = images.load(bytes);
                        self.preview.snapshots[usize::from(self.preview.mode == Mode::Live)] =
                            Some((revision, image.clone()));
                        self.preview.snapshot = Some(image);
                    }
                    if let Some(request) = &mut self.capture {
                        request.browser_arrived();
                    }
                }
                Event::Ready => {
                    self.preview.message = "WebView2 ready".into();
                }
                Event::Loaded(revision) => {
                    if revision == self.preview.revision {
                        self.preview.loaded = Some(revision);
                        if self.preview.mode != Mode::Live
                            && let Some(id) = self.preview.select_on_load.take()
                            && let Some(host) = &self.preview.host
                            && let Ok(id) = serde_json::to_string(&id)
                        {
                            let _=host.evaluate(0,&format!("document.getElementById({id})?.dispatchEvent(new MouseEvent('click',{{bubbles:true}}))"));
                        }
                        if let Some(anchor) = self.preview.anchor.take() {
                            self.scroll_anchor(&anchor);
                        }
                        if let Some(host) = &self.preview.host {
                            let _ = host.capture();
                        }
                        self.preview.message = if self.preview.mode == Mode::Live {
                            "Live · website scripts enabled"
                        } else {
                            "Select an element · double-click text to edit"
                        }
                        .into();
                        if let (Some(host), Some(id)) = (&self.preview.host, self.preview.selected)
                        {
                            let _ = host.select(id, revision);
                        }
                    }
                }
                Event::Error(e) => {
                    self.preview.pending_mode = None;
                    if self.capture.is_some() {
                        eprintln!("Native preview error: {e}");
                        tx.close_window();
                    }
                    self.preview.message = e.clone();
                    self.notice(format!("WebView2: {e}"), true);
                }
                Event::Message(value) => {
                    if value["revision"].as_u64() != Some(self.preview.revision)
                        || matches!(self.preview.mode, Mode::Live | Mode::Code)
                    {
                        continue;
                    }
                    if value["operation"] == "editing" {
                        self.preview.editing = value["value"].as_bool() == Some(true);
                        continue;
                    }
                    if value["operation"] == "committed" {
                        self.preview.editing = false;
                        if let Some(mode) = self.preview.pending_mode.take() {
                            self.set_mode(mode, tx);
                        }
                        continue;
                    }
                    let Some(id) = value["id"].as_u64().and_then(|n| usize::try_from(n).ok())
                    else {
                        continue;
                    };
                    let Some(target) = self.preview_index() else {
                        continue;
                    };
                    if self.docs.get(target).is_none_or(|d| {
                        d.id != self.preview.document
                            || self
                                .preview
                                .model
                                .as_ref()
                                .is_none_or(|m| m.source != d.edit.text)
                            || id >= self.preview.model.as_ref().map_or(0, |m| m.elements.len())
                    }) {
                        continue;
                    }
                    match value["operation"].as_str() {
                        Some("select") => {
                            let passive = value["passive"].as_bool() == Some(true);
                            if !passive {
                                self.tools = crate::authoring::ToolPanel::Properties;
                            }
                            let node = &self
                                .preview
                                .model
                                .as_ref()
                                .expect("validated model")
                                .elements[id];
                            if !passive {
                                self.docs[target].edit.anchor = node.opening.start;
                                self.docs[target].edit.focus = node.opening.end;
                            }
                            if !passive && let Some(host) = &self.preview.host {
                                let _ = host.capture();
                            }
                            self.preview.selected = Some(id);
                            let attribute = node
                                .attributes
                                .get(&self.preview.attribute.text)
                                .cloned()
                                .unwrap_or_default();
                            let computed = serde_json::from_value(value["computed"].clone())
                                .unwrap_or_default();
                            self.preview.refresh_fields(
                                id,
                                value["text"].as_str().unwrap_or("").into(),
                                attribute,
                                computed,
                                tx,
                            );
                        }
                        Some("context") => {
                            self.preview.selected = Some(id);
                            if let (Some(x), Some(y)) = (value["x"].as_f64(), value["y"].as_f64())
                                && x.is_finite()
                                && y.is_finite()
                            {
                                self.context = Some(rune::PointerPress {
                                    x: self.preview.bounds[0]
                                        + (x as f32).clamp(0.0, self.preview.bounds[2]),
                                    y: self.preview.bounds[1]
                                        + (y as f32).clamp(0.0, self.preview.bounds[3]),
                                });
                                if self.capture.is_some() {
                                    eprintln!("Canvas context opened: {:?}", self.context);
                                }
                            }
                        }
                        Some("text") => {
                            let Some(text) = value["value"].as_str() else {
                                continue;
                            };
                            let patch = self
                                .preview
                                .model
                                .as_ref()
                                .expect("validated model")
                                .text(id, text);
                            if self.preview.text.text != text {
                                self.preview.text = TextEdit::new(text);
                            }
                            self.apply_visual_patch(patch, tx);
                        }
                        _ => {}
                    }
                }
                Event::Navigate(url, user) => {
                    if let Some(root) = &self.preview.root
                        && let Ok((path, anchor)) = websmith_renderer::local_navigation(root, &url)
                    {
                        if self.docs.get(self.active).and_then(|d| d.path.as_ref()) == Some(&path) {
                            if let Some(anchor) = anchor {
                                self.scroll_anchor(&anchor);
                            }
                        } else {
                            self.preview.anchor = anchor;
                            self.open(path);
                        }
                    } else if user
                        && (url.starts_with("https://")
                            || url.starts_with("http://")
                            || url.starts_with("mailto:"))
                    {
                        if let Err(e) = tx.open_url(&url) {
                            self.notice(e.to_string(), true);
                        }
                    } else {
                        self.notice("Navigation is outside the current project", false);
                    }
                }
                Event::Shortcut(key, shift) => {
                    if matches!(key, 0x5a | 0x59) {
                        if let Some(doc) = self.docs.get_mut(self.active) {
                            if key == 0x59 || shift {
                                doc.edit.redo();
                            } else {
                                doc.edit.undo();
                            }
                        }
                        self.source_changed(tx);
                    } else {
                        let key = if key == 9 {
                            rune::Key::Tab
                        } else {
                            rune::Key::Command(
                                char::from_u32(key).unwrap_or_default().to_ascii_lowercase(),
                            )
                        };
                        self.key(
                            &rune::KeyEvent {
                                key,
                                mods: rune::Mods {
                                    ctrl: true,
                                    cmd: true,
                                    shift,
                                    ..Default::default()
                                },
                            },
                            tx,
                        );
                    }
                }
            }
        }
        let Some(target) = self.preview_index() else {
            return changed;
        };
        if self.home {
            return changed;
        }
        if self.preview.host.is_none() && self.preview.parent.is_some() {
            self.start_preview();
        }
        self.activate_preview();
        // Present newer snapshots of this document while typing continues. Browser
        // drafts still require an exact source match before modifying the editor.
        let prepared = self
            .preview
            .worker
            .as_ref()
            .and_then(|worker| worker.take());
        if let Some(result) = prepared {
            match result {
                Ok(result) if self.can_present(&result, target) => {
                    if self.preview.preparing == Some((result.epoch, result.document)) {
                        self.preview.preparing = None;
                    }
                    self.accept_prepared(result, tx);
                    changed = true;
                }
                Ok(_) => {}
                Err(error) => {
                    self.preview.preparing = None;
                    self.notice(error, true);
                }
            }
        }
        let doc = &self.docs[target];
        let switched = self.preview.document != doc.id;
        if !switched
            && self
                .preview
                .model
                .as_ref()
                .is_some_and(|m| m.source == doc.edit.text)
            && self.preview.pending.is_none()
        {
            return changed;
        }
        if !switched && self.preview.pending.is_some_and(|due| due > now) {
            return changed;
        }
        if self.preview.preparing == Some((self.preview.edit_epoch, doc.id)) {
            return changed;
        }
        let root = self
            .project_root
            .clone()
            .filter(|root| doc.path.as_ref().is_some_and(|p| p.starts_with(root)))
            .or_else(|| {
                doc.path
                    .as_ref()
                    .and_then(|p| p.parent().map(|p| p.to_owned()))
            })
            .unwrap_or_else(|| std::env::temp_dir().join("webryft-unsaved-preview"));
        let relative = doc
            .path
            .as_ref()
            .and_then(|p| p.strip_prefix(&root).ok())
            .unwrap_or_else(|| std::path::Path::new("index.html"))
            .to_owned();
        let mut overrides = BTreeMap::new();
        for d in &self.docs {
            if d.language() == "CSS"
                && let Some(relative) = d.path.as_ref().and_then(|p| p.strip_prefix(&root).ok())
                && let Ok(url) = websmith_renderer::document_url(relative, 0)
            {
                overrides.insert(
                    url.split('?').next().unwrap_or(&url).to_owned(),
                    d.snapshot(),
                );
            }
        }
        let request = crate::synchronization::Request {
            epoch: self.preview.edit_epoch,
            document: doc.id,
            source: doc.snapshot(),
            root,
            relative,
            overrides,
        };
        self.preview.preparing = Some((self.preview.edit_epoch, doc.id));
        self.preview.pending = None;
        self.preview.first_pending = None;
        if self.preview.parent.is_some() {
            if self.preview.worker.is_none()
                && let Some(wake) = self.preview_waker()
            {
                match crate::synchronization::Worker::new(wake) {
                    Ok(worker) => self.preview.worker = Some(worker),
                    Err(e) => {
                        self.notice(e, true);
                        return true;
                    }
                }
            }
            if let Some(worker) = &self.preview.worker
                && let Err(e) = worker.submit(request)
            {
                self.notice(e, true);
            }
        } else {
            // Headless source transforms use the same pure preparation function;
            // actual desktop windows always prepare on the background worker.
            match crate::synchronization::prepare(request) {
                Ok(prepared) => {
                    self.preview.preparing = None;
                    self.accept_prepared(prepared, tx);
                }
                Err(e) => self.notice(e, true),
            }
        }
        true
    }
    fn can_present(&self, prepared: &crate::synchronization::Prepared, target: usize) -> bool {
        let Some(doc) = self.docs.get(target) else {
            return false;
        };
        prepared.document == doc.id
            && prepared.epoch <= self.preview.edit_epoch
            && (prepared.epoch < self.preview.edit_epoch || prepared.model.source == doc.edit.text)
            && (self.preview.document != prepared.document
                || prepared.epoch > self.preview.presented_epoch
                || (prepared.epoch == self.preview.edit_epoch
                    && self
                        .preview
                        .model
                        .as_ref()
                        .is_none_or(|old| old.source != prepared.model.source)))
    }
    fn accept_prepared(&mut self, prepared: crate::synchronization::Prepared, _tx: &mut Tx) {
        let switched = self.preview.document != prepared.document;
        self.preview.presented_epoch = prepared.epoch;
        if switched || self.preview.force_refresh {
            self.preview.editing = false;
            self.preview.pending_mode = None;
        }
        self.preview.revision += 1;
        self.preview.loaded = None;
        let url = match websmith_renderer::document_url(&prepared.relative, self.preview.revision) {
            Ok(url) => url,
            Err(e) => {
                self.notice(e, true);
                return;
            }
        };
        let live =
            Page {
                root: prepared.root.clone(),
                url: url.clone(),
                html: prepared.model.source.clone(),
                revision: self.preview.revision,
                live: true,
                overrides: prepared.overrides.clone(),
                source_token: Some(prepared.model.source.identity()),
                semantics: Some(prepared.semantics.clone()),
                text_delta: prepared.model.change.as_ref().map(|delta| {
                    websmith_renderer::TextDelta {
                        base: delta.base,
                        node: delta.node,
                        tag: delta.tag.clone(),
                        original_id: delta.original_id.clone(),
                        value: delta.value.clone(),
                    }
                }),
            };
        let design = Page {
            root: prepared.root.clone(),
            url,
            html: prepared.design,
            revision: self.preview.revision,
            live: false,
            overrides: prepared.overrides,
            source_token: live.source_token,
            semantics: live.semantics.clone(),
            text_delta: live.text_delta.clone(),
        };
        if let Some(host) = &self.preview.host {
            if switched || self.preview.force_refresh {
                host.invalidate();
            }
            if let Err(e) = host.prepare(design) {
                self.notice(e, true);
                return;
            }
            if (self.preview.live_started || self.preview.mode == Mode::Live)
                && let Err(e) = host.prepare(live.clone())
            {
                self.notice(e, true);
                return;
            }
            if self.preview.mode == Mode::Live {
                self.preview.live_started = true;
            }
        }
        self.preview.force_refresh = false;
        self.preview.live_page = Some(live);
        self.preview.root = Some(prepared.root);
        if switched || !self.preview.visual_selection {
            self.preview.selected = None;
            self.preview.form_selection = None;
            self.preview.computed.clear();
        }
        self.preview.visual_selection = false;
        self.preview.document = prepared.document;
        self.preview.model = Some(prepared.model);
    }
}
