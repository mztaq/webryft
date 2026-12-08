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

#[derive(Clone, serde::Deserialize)]
pub struct DomNode {
    pub source: Option<usize>,
    pub name: String,
    pub depth: u32,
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
    form_selection: Option<usize>,
    text_baseline: String,
    attribute_baseline: String,
    css_baseline: String,
    pub select_on_load: Option<String>,
    root: Option<std::path::PathBuf>,
    anchor: Option<String>,
    visual_selection: bool,
    pub dom: Vec<DomNode>,
    pub dom_query: TextEdit,
    parent: Option<isize>,
    pub host: Option<Host>,
    pub snapshot: Option<rune::image::Image>,
    images: Option<rune::image::ImageCache>,
    sender: mpsc::Sender<Event>,
    receiver: mpsc::Receiver<Event>,
    pub mode: Mode,
    pub model: Option<Html>,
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
            form_selection: None,
            text_baseline: String::new(),
            attribute_baseline: String::new(),
            css_baseline: String::new(),
            select_on_load: None,
            root: None,
            anchor: None,
            visual_selection: false,
            dom: Vec::new(),
            dom_query: TextEdit::new(""),
            parent: None,
            host: None,
            snapshot: None,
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
    pub fn refresh_preview(&mut self, tx: &mut Tx) {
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
        self.preview.visual_selection = false;
        self.checkpoint_active();
        self.preview.pending = Some(tx.clock() + 0.25);
        tx.wake_after_key(
            rune::WakeKey::new(0x5752594654505256),
            Duration::from_millis(250),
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
    fn apply_visual_patch(&mut self, patch: Result<Patch, String>, tx: &mut Tx) {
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
        self.preview.bounds = bounds;
        self.preview.scale = scale;
        self.preview_visibility();
    }
    pub fn preview_visibility(&self) {
        if let Some(host) = &self.preview.host {
            let visible = !self.home
                && self.preview.mode != Mode::Code
                && self.menu.is_none()
                && !self.palette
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
                        self.preview.snapshot = Some(images.load(bytes));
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
                    if self.capture.is_some() {
                        eprintln!("Native preview error: {e}");
                        tx.close_window();
                    }
                    self.preview.message = e.clone();
                    self.notice(format!("WebView2: {e}"), true);
                }
                Event::Message(value) => {
                    if value["revision"].as_u64() != Some(self.preview.revision)
                        || self.preview.mode == Mode::Live
                    {
                        continue;
                    }
                    if value["operation"] == "dom" {
                        if let Ok(nodes) =
                            serde_json::from_value::<Vec<DomNode>>(value["nodes"].clone())
                        {
                            self.preview.dom = nodes.into_iter().take(2000).collect();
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
                            let node = &self
                                .preview
                                .model
                                .as_ref()
                                .expect("validated model")
                                .elements[id];
                            self.docs[target].edit.anchor = node.opening.start;
                            self.docs[target].edit.focus = node.opening.end;
                            if let Some(host) = &self.preview.host {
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
        if self.home || self.preview.mode == Mode::Code {
            return changed;
        }
        if self.preview.host.is_none() && self.preview.parent.is_some() {
            self.start_preview();
        }
        let doc = &self.docs[target];
        let switched =
            self.preview.document != doc.id || self.preview.rendered_mode != self.preview.mode;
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
        self.preview.pending = None;
        let model = Html::parse(&doc.edit.text);
        self.preview.revision += 1;
        self.preview.loaded = None;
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
        if !root.exists()
            && let Err(e) = std::fs::create_dir_all(&root)
        {
            self.notice(format!("Preview folder: {e}"), true);
            return true;
        }
        let relative = doc
            .path
            .as_ref()
            .and_then(|p| p.strip_prefix(&root).ok())
            .unwrap_or_else(|| std::path::Path::new("index.html"));
        let url = match websmith_renderer::document_url(relative, self.preview.revision) {
            Ok(u) => u,
            Err(e) => {
                self.notice(e, true);
                return true;
            }
        };
        let mut overrides = BTreeMap::new();
        for d in &self.docs {
            if d.language() == "CSS"
                && let Some(relative) = d.path.as_ref().and_then(|p| p.strip_prefix(&root).ok())
                && let Ok(url) = websmith_renderer::document_url(relative, 0)
            {
                overrides.insert(
                    url.split('?').next().unwrap_or(&url).to_owned(),
                    d.edit.text.clone(),
                );
            }
        }
        self.preview.root = Some(root.clone());
        let page = Page {
            root,
            url,
            html: if self.preview.mode == Mode::Live {
                model.source.clone()
            } else {
                model.preview()
            },
            revision: self.preview.revision,
            live: self.preview.mode == Mode::Live,
            overrides,
        };
        let document = doc.id;
        if let Some(host) = &self.preview.host
            && let Err(e) = host.load(page)
        {
            self.notice(e, true);
        }
        if switched || !self.preview.visual_selection {
            self.preview.selected = None;
            self.preview.form_selection = None;
            self.preview.computed.clear();
        }
        self.preview.visual_selection = false;
        let mut depths: Vec<u32> = Vec::with_capacity(model.elements.len());
        self.preview.dom = model
            .elements
            .iter()
            .enumerate()
            .take(2000)
            .map(|(id, node)| {
                let depth = node.parent.map_or(0, |p| depths[p] + 1);
                depths.push(depth);
                DomNode {
                    source: Some(id),
                    name: format!(
                        "{}{}",
                        node.tag,
                        node.attributes
                            .get("id")
                            .map(|s| format!("#{s}"))
                            .unwrap_or_default()
                    ),
                    depth,
                }
            })
            .collect();
        self.preview.document = document;
        self.preview.rendered_mode = self.preview.mode;
        self.preview.model = Some(model);
        true
    }
}
