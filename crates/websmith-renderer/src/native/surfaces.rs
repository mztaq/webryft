//! Persistent static-editor and script-enabled canvases. Live never receives the
//! authoring bridge; switching chooses a retained controller, not a new page.
use super::*;
use std::cell::Cell;

pub struct Host {
    design: Surface,
    live: Surface,
    active: Rc<Cell<bool>>,
    layout: RefCell<([f32; 4], f64, bool)>,
}
impl Host {
    pub fn attach(
        parent: isize,
        sender: Sender<Event>,
        wake: Arc<dyn Fn() + Send + Sync>,
        data: &std::path::Path,
    ) -> Result<Self, String> {
        let active = Rc::new(Cell::new(false));
        Ok(Self {
            design: Surface::attach(
                parent,
                sender.clone(),
                wake.clone(),
                data,
                false,
                active.clone(),
            )?,
            live: Surface::attach(parent, sender, wake, data, true, active.clone())?,
            active,
            layout: RefCell::new(([0.0; 4], 1.0, false)),
        })
    }
    fn current(&self) -> &Surface {
        if self.active.get() {
            &self.live
        } else {
            &self.design
        }
    }
    pub fn activate(&self, live: bool) -> Result<(), String> {
        if self.active.replace(live) != live {
            let (bounds, scale, visible) = *self.layout.borrow();
            self.layout(bounds, scale, visible)?;
        }
        incremental::flush(&self.current().0)
    }
    pub fn ready(&self, revision: u64) -> bool {
        self.current().0.borrow().loaded.get() == Some(revision)
    }
    pub fn invalidate(&self) {
        self.design.0.borrow().world.set(None);
        self.live.0.borrow().world.set(None);
    }
    pub fn load(&self, page: Page) -> Result<(), String> {
        self.activate(page.live)?;
        self.prepare(page)
    }
    pub fn prepare(&self, page: Page) -> Result<(), String> {
        if page.live {
            self.live.load(page)
        } else {
            self.design.load(page)
        }
    }
    pub fn layout(&self, bounds: [f32; 4], scale: f64, visible: bool) -> Result<(), String> {
        *self.layout.borrow_mut() = (bounds, scale, visible);
        self.design
            .layout(bounds, scale, visible && !self.active.get())?;
        self.live
            .layout(bounds, scale, visible && self.active.get())?;
        if visible {
            incremental::flush(&self.current().0)?;
        }
        Ok(())
    }
    pub fn drain_resources(&self) -> Result<(), String> {
        self.design.drain_resources()?;
        self.live.drain_resources()
    }
    pub fn select(&self, id: usize, revision: u64) -> Result<(), String> {
        self.design.select(id, revision)
    }
    pub fn restore_selection(&self, revision: u64) -> Result<(), String> {
        incremental::command(&self.design.0, "restore", 0, revision)
    }
    pub fn commit_text(&self, revision: u64) -> Result<(), String> {
        incremental::command(&self.design.0, "commit", 0, revision)
    }
    pub fn edit_text(&self, id: usize, revision: u64) -> Result<(), String> {
        self.design.edit_text(id, revision)
    }
    pub fn evaluate(&self, request: u64, script: &str) -> Result<(), String> {
        self.current().evaluate(request, script)
    }
    pub fn capture(&self) -> Result<(), String> {
        self.current().capture()
    }
    pub fn presentation_marker(&self, id: u32) -> Result<(), String> {
        presentation::marker(&self.current().0, id)
    }
    pub fn presentation_observed(&self, id: u32) -> Option<bool> {
        presentation::observed(&self.current().0, id)
    }
    pub fn close(&self) {
        self.design.close();
        self.live.close();
    }
    pub fn metrics(&self) -> serde_json::Value {
        let design = self.design.metrics();
        let live = self.live.metrics();
        serde_json::json!({"design":design,"live":live,"navigations":design["navigations"].as_u64().unwrap_or(0)+live["navigations"].as_u64().unwrap_or(0),"captures":design["captures"].as_u64().unwrap_or(0)+live["captures"].as_u64().unwrap_or(0),"loads":design["loads"].as_u64().unwrap_or(0)+live["loads"].as_u64().unwrap_or(0),"shared_environment":Rc::ptr_eq(self.design.0.borrow().environment_lease.as_ref().expect("lease"),self.live.0.borrow().environment_lease.as_ref().expect("lease"))})
    }
}
