//! STA-only Win32/COM boundary. All objects are !Send and callbacks hold Weak owners.
mod environment;
mod incremental;
mod presentation;
mod resources;
mod surfaces;
mod telemetry;
#[cfg(test)]
mod tests;
use super::{Event, Page};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
};
pub use surfaces::Host;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CapturePreviewCompletedHandler, CoTaskMemPWSTR,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebResourceRequestedEventHandler,
};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND, RECT},
        System::{
            Com::*,
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
        },
        UI::{
            Shell::SHCreateMemStream,
            WindowsAndMessaging::{GetWindowThreadProcessId, IsWindow},
        },
    },
    core::{HSTRING, Interface, PCWSTR, PWSTR},
};

thread_local! { static HOSTS: RefCell<Vec<std::rc::Weak<RefCell<Inner>>>> = const { RefCell::new(Vec::new()) }; }

pub fn close_all() {
    HOSTS.with(|hosts| {
        for owner in hosts.borrow_mut().drain(..).filter_map(|w| w.upgrade()) {
            Surface(owner).close();
        }
    });
}

struct Inner {
    world: std::cell::Cell<Option<i64>>,
    binding_receiver: Option<ICoreWebView2DevToolsProtocolEventReceiver>,
    busy: bool,
    queued: Option<Page>,
    patches: u64,
    dom_ms: std::cell::Cell<Option<f64>>,
    telemetry: telemetry::Telemetry,
    live: bool,
    active: Rc<std::cell::Cell<bool>>,
    loaded: std::cell::Cell<Option<u64>>,
    environment_lease: Option<Rc<RefCell<environment::Environment>>>,
    loads: u64,
    navigations: std::cell::Cell<u64>,
    captures: std::cell::Cell<u64>,
    capture_busy: std::cell::Cell<bool>,
    capture_pending: std::cell::Cell<bool>,
    navigation: std::cell::Cell<u64>,
    navigation_revision: std::cell::Cell<u64>,
    diagnostics: bool,
    environment: Option<ICoreWebView2Environment>,
    io: resources::Pool,
    replies: Receiver<resources::Reply>,
    resources: std::collections::BTreeMap<
        u64,
        (
            ICoreWebView2WebResourceRequestedEventArgs,
            ICoreWebView2Deferral,
        ),
    >,
    next_resource: u64,
    controller: Option<ICoreWebView2Controller>,
    view: Option<ICoreWebView2>,
    page: Option<Page>,
    bounds: RECT,
    parent: HWND,
    scale: f64,
    visible: bool,
    closed: bool,
    sender: Sender<Event>,
    wake: Arc<dyn Fn() + Send + Sync>,
    _apartment: Apartment,
}
struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}
impl Inner {
    fn emit(&self, event: Event) {
        if self.closed {
            return;
        }
        if let Event::Loaded(revision) = &event {
            self.loaded.set(Some(*revision));
        }
        if self.live != self.active.get()
            && matches!(
                event,
                Event::Loaded(_)
                    | Event::Message(_)
                    | Event::Capture(..)
                    | Event::Navigate(..)
                    | Event::Shortcut(..)
            )
        {
            return;
        }
        let _ = self.sender.send(event);
        (self.wake)();
    }
}

/// A child canvas owned by the UI thread. Call `close` in the parent's synchronous
/// window-release hook, before Rune destroys its HWND. No COM object crosses threads.
struct Surface(Rc<RefCell<Inner>>);
impl Surface {
    pub fn attach(
        parent: isize,
        sender: Sender<Event>,
        wake: Arc<dyn Fn() + Send + Sync>,
        data: &std::path::Path,
        live: bool,
        active: Rc<std::cell::Cell<bool>>,
    ) -> Result<Self, String> {
        // SAFETY: validate both HWND liveness and ownership before using it. The
        // application synchronously closes this child before destroying the parent.
        unsafe {
            let hwnd = HWND(parent as *mut _);
            let mut process = 0;
            if !IsWindow(Some(hwnd)).as_bool()
                || GetWindowThreadProcessId(hwnd, Some(&mut process)) != GetCurrentThreadId()
                || process != GetCurrentProcessId()
            {
                return Err("Preview parent must belong to the current UI thread".into());
            }
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|e| e.to_string())?;
            let apartment = Apartment;
            let (io, replies) =
                resources::Pool::new(sender.clone(), wake.clone()).map_err(|e| e.to_string())?;
            let inner = Rc::new(RefCell::new(Inner {
                world: Default::default(),
                binding_receiver: None,
                busy: false,
                queued: None,
                patches: 0,
                dom_ms: Default::default(),
                telemetry: Default::default(),
                live,
                active,
                loaded: Default::default(),
                environment_lease: None,
                loads: 0,
                navigations: Default::default(),
                captures: Default::default(),
                capture_busy: Default::default(),
                capture_pending: Default::default(),
                navigation: std::cell::Cell::new(0),
                navigation_revision: std::cell::Cell::new(0),
                diagnostics: std::env::args().any(|a| a == "--capture-workspace"),
                environment: None,
                io,
                replies,
                resources: Default::default(),
                next_resource: 0,
                controller: None,
                view: None,
                page: None,
                // Prewarming must use a real viewport, even before Rune has
                // shown a canvas. A zero-width browser can create enormous
                // line layouts for large documents while it is hidden.
                bounds: RECT {
                    left: 0,
                    top: 0,
                    right: 1024,
                    bottom: 768,
                },
                parent: hwnd,
                scale: 1.0,
                visible: false,
                closed: false,
                sender,
                wake,
                _apartment: apartment,
            }));
            let lease = environment::attach(&inner, hwnd, data)?;
            inner.borrow_mut().environment_lease = Some(lease);
            HOSTS.with(|hosts| hosts.borrow_mut().push(Rc::downgrade(&inner)));
            Ok(Self(inner))
        }
    }
    pub fn close(&self) {
        let mut inner = self.0.borrow_mut();
        inner.closed = true;
        inner.io.cancel();
        if let Some(c) = inner.controller.take() {
            unsafe {
                let _ = c.Close();
            }
        }
        inner.view = None;
        inner.environment = None;
        for (_, (_, deferral)) in std::mem::take(&mut inner.resources) {
            unsafe {
                let _ = deferral.Complete();
            }
        }
    }
    pub fn layout(&self, bounds: [f32; 4], scale: f64, visible: bool) -> Result<(), String> {
        let mut inner = self.0.borrow_mut();
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let [x, y, w, h] = bounds.map(|n| (f64::from(n) * scale).round() as i32);
        let usable = bounds.iter().all(|n| n.is_finite()) && w > 0 && h > 0;
        let visible = visible && usable;
        let rect = RECT {
            left: x,
            top: y,
            right: x.saturating_add(w),
            bottom: y.saturating_add(h),
        };
        unsafe {
            if usable && inner.scale != scale {
                if let Some(c) = &inner.controller {
                    c.cast::<ICoreWebView2Controller3>()
                        .and_then(|c| c.SetRasterizationScale(scale))
                        .map_err(|e| e.to_string())?;
                }
                inner.scale = scale;
            }
            if usable && inner.bounds != rect {
                if let Some(c) = &inner.controller {
                    c.SetBounds(rect).map_err(|e| e.to_string())?;
                }
                inner.bounds = rect;
            }
            if inner.visible != visible {
                if let Some(c) = &inner.controller {
                    c.SetIsVisible(visible).map_err(|e| e.to_string())?;
                }
                inner.visible = visible;
            }
        }
        let resume_capture = visible && inner.capture_pending.get();
        drop(inner);
        if resume_capture {
            capture(&self.0)?;
        }
        Ok(())
    }
    pub fn load(&self, page: Page) -> Result<(), String> {
        incremental::load(&self.0, page)
    }
    pub fn metrics(&self) -> serde_json::Value {
        let inner = self.0.borrow();
        serde_json::json!({"loads":inner.loads,"navigations":inner.navigations.get(),"captures":inner.captures.get(),"controller_ready":inner.controller.is_some(),"patches":inner.patches,"last_dom_ms":inner.dom_ms.get(),"ipc":inner.telemetry.ipc,"capture_samples":inner.telemetry.captures})
    }
    pub fn select(&self, id: usize, revision: u64) -> Result<(), String> {
        self.element_command("select", id, revision)
    }
    pub fn edit_text(&self, id: usize, revision: u64) -> Result<(), String> {
        self.element_command("edit", id, revision)
    }
    fn element_command(&self, operation: &str, id: usize, revision: u64) -> Result<(), String> {
        incremental::command(&self.0, operation, id, revision)
    }
    pub fn drain_resources(&self) -> Result<(), String> {
        let mut inner = self.0.borrow_mut();
        while let Ok((id, result)) = inner.replies.try_recv() {
            let Some((args, deferral)) = inner.resources.remove(&id) else {
                continue;
            };
            let result = if let Some(env) = &inner.environment {
                unsafe {
                    match result {
                        Ok((file, mime)) => websmith_native::file_stream(file).and_then(|stream| {
                            respond_stream(env, &args, &stream, mime, 200, false)
                        }),
                        Err(_) => respond(
                            env,
                            &args,
                            b"Local resource unavailable",
                            "text/plain",
                            404,
                            false,
                        ),
                    }
                }
            } else {
                Ok(())
            };
            unsafe {
                let _ = deferral.Complete();
            }
            result.map_err(|e| e.to_string())?;
        }
        drop(inner);
        incremental::flush(&self.0)
    }
    /// Developer automation uses the real Chromium DOM; never exposed to web content.
    pub fn evaluate(&self, request: u64, script: &str) -> Result<(), String> {
        let inner = self.0.borrow();
        let view = inner.view.as_ref().ok_or("WebView2 is not ready")?;
        let weak = Rc::downgrade(&self.0);
        unsafe {
            view.ExecuteScript(
                &HSTRING::from(script),
                &ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
                    if let Some(owner) = weak.upgrade() {
                        match result {
                            Ok(()) => owner.borrow().emit(Event::Script(request, json)),
                            Err(e) => owner.borrow().emit(Event::Error(e.to_string())),
                        }
                    }
                    Ok(())
                })),
            )
            .map_err(|e| e.to_string())
        }
    }
    pub fn capture(&self) -> Result<(), String> {
        capture(&self.0)
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.close();
    }
}

unsafe fn capture_bytes(stream: &IStream) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME)?;
        if stat.cbSize > 64 * 1024 * 1024 {
            return Err(E_FAIL.into());
        }
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; stat.cbSize as usize];
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        bytes.truncate(read as usize);
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(E_FAIL.into());
        }
        Ok(bytes)
    }
}

unsafe fn navigate(owner: &Rc<RefCell<Inner>>) -> windows::core::Result<()> {
    let mut inner = owner.borrow_mut();
    if inner.view.is_some() && inner.page.is_some() {
        inner.io.cancel();
        for (_, (_, deferral)) in std::mem::take(&mut inner.resources) {
            unsafe {
                let _ = deferral.Complete();
            }
        }
    }
    let (Some(view), Some(page)) = (&inner.view, &inner.page) else {
        return Ok(());
    };
    unsafe {
        // Disabling the engine also suppresses DOM callbacks installed by the
        // host. Design documents instead block website scripts using a response
        // CSP; ExecuteScript installs the trusted, narrow authoring bridge.
        view.Settings()?.SetIsScriptEnabled(true)?;
        inner.navigations.set(inner.navigations.get() + 1);
        view.Navigate(&HSTRING::from(&page.url))
    }
}

unsafe fn configure(
    owner: &Rc<RefCell<Inner>>,
    environment: &ICoreWebView2Environment,
    controller: &ICoreWebView2Controller,
) -> windows::core::Result<()> {
    unsafe {
        let view = controller.CoreWebView2()?;
        let settings = view.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        controller.SetBounds(owner.borrow().bounds)?;
        let dpi = controller.cast::<ICoreWebView2Controller3>()?;
        dpi.SetShouldDetectMonitorScaleChanges(false)?;
        dpi.SetRasterizationScale(owner.borrow().scale)?;
        controller.SetIsVisible(owner.borrow().visible)?;
        let mut token = 0;
        let weak = Rc::downgrade(owner);
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let (Some(owner), Some(args)) = (weak.upgrade(), args) else {
                    return Ok(());
                };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                    && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                {
                    return Ok(());
                }
                let mut key = 0;
                args.VirtualKey(&mut key)?;
                use windows::Win32::UI::Input::KeyboardAndMouse::{
                    GetKeyState, VK_CONTROL, VK_SHIFT,
                };
                let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                let inner = owner.borrow();
                let design = inner.page.as_ref().is_some_and(|p| !p.live);
                if ctrl
                    && (matches!(key, 0x53 | 0x4f | 0x50 | 0x4e | 0x57 | 0x09)
                        || design && matches!(key, 0x5a | 0x59))
                {
                    args.SetHandled(true)?;
                    inner.emit(Event::Shortcut(key, shift));
                }
                Ok(())
            })),
            &mut token,
        )?;
        let weak = Rc::downgrade(owner);
        let env = environment.clone();
        view.AddWebResourceRequestedFilter(
            &HSTRING::from("https://webryft.local/*"),
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
        )?;
        view.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let (Some(owner), Some(args)) = (weak.upgrade(), args) else {
                    return Ok(());
                };
                let mut inner = owner.borrow_mut();
                let Some(page) = &inner.page else {
                    return Ok(());
                };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let uri = CoTaskMemPWSTR::from(uri).to_string();
                if inner.diagnostics {
                    eprintln!("Preview request: {uri} (document {})", page.url);
                }
                let stale_document = url::Url::parse(&uri).is_ok_and(|url| {
                    url.query_pairs()
                        .any(|(name, _)| name == "__webryft_revision")
                }) && uri != page.url;
                if stale_document {
                    respond(
                        &env,
                        &args,
                        b"Superseded preview revision",
                        "text/plain",
                        410,
                        !page.live,
                    )?;
                    return Ok(());
                }
                let response = if uri == page.url {
                    Some((page.html.as_str(), "text/html; charset=utf-8"))
                } else {
                    page.overrides
                        .get(uri.split('?').next().unwrap_or(&uri))
                        .map(|s| (s.as_str(), "text/css; charset=utf-8"))
                };
                if let Some((source, mime)) = response {
                    respond(&env, &args, source.as_bytes(), mime, 200, !page.live)?;
                } else if uri.len() > 16 * 1024 {
                    respond(
                        &env,
                        &args,
                        b"Resource URL exceeds its limit",
                        "text/plain",
                        414,
                        false,
                    )?;
                } else if inner.resources.len() < resources::MAX_PENDING {
                    let root = page.root.clone();
                    let deferral = args.GetDeferral()?;
                    inner.next_resource += 1;
                    let id = inner.next_resource;
                    inner.resources.insert(id, (args, deferral));
                    if inner.io.submit(id, root, uri).is_err()
                        && let Some((args, deferral)) = inner.resources.remove(&id)
                    {
                        let result = respond(
                            &env,
                            &args,
                            b"Asset queue is full",
                            "text/plain",
                            429,
                            false,
                        );
                        let _ = deferral.Complete();
                        result?;
                    }
                } else {
                    respond(
                        &env,
                        &args,
                        b"Too many concurrent resource requests",
                        "text/plain",
                        429,
                        false,
                    )?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        let weak = Rc::downgrade(owner);
        view.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let (Some(owner), Some(args)) = (weak.upgrade(), args) else {
                    return Ok(());
                };
                let inner = owner.borrow();
                let Some(page) = &inner.page else {
                    args.SetCancel(true)?;
                    return Ok(());
                };
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = CoTaskMemPWSTR::from(uri).to_string();
                let mut navigation = 0;
                args.NavigationId(&mut navigation)?;
                if inner.diagnostics {
                    eprintln!(
                        "Preview navigation {navigation}: {uri} (document {})",
                        page.url
                    );
                }
                if uri.split('#').next() != Some(page.url.as_str()) {
                    args.SetCancel(true)?;
                    // Superseded app navigations are not website link clicks.
                    if url::Url::parse(&uri).is_ok_and(|url| {
                        url.query_pairs()
                            .any(|(name, _)| name == "__webryft_revision")
                    }) {
                        return Ok(());
                    }
                    let mut user = windows::core::BOOL::default();
                    args.IsUserInitiated(&mut user)?;
                    inner.emit(Event::Navigate(uri, user.as_bool()));
                } else {
                    inner.navigation.set(navigation);
                    inner.navigation_revision.set(page.revision);
                }
                Ok(())
            })),
            &mut token,
        )?;
        let weak = Rc::downgrade(owner);
        view.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (Some(owner), Some(view), Some(args)) = (weak.upgrade(), sender, args) else {
                    return Ok(());
                };
                let inner = owner.borrow();
                let Some(page) = &inner.page else {
                    return Ok(());
                };
                let mut navigation = 0;
                args.NavigationId(&mut navigation)?;
                if inner.navigation.get() != navigation
                    || inner.navigation_revision.get() != page.revision
                {
                    return Ok(());
                }
                let mut success = windows::core::BOOL::default();
                args.IsSuccess(&mut success)?;
                if !success.as_bool() {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                    args.WebErrorStatus(&mut status)?;
                    let message = format!(
                        "Website preview navigation {navigation} failed ({status:?}) at {}",
                        page.url
                    );
                    drop(inner);
                    incremental::failed(&owner, message);
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                view.Source(&mut uri)?;
                if CoTaskMemPWSTR::from(uri).to_string() != page.url {
                    return Ok(());
                }
                incremental::installed(&owner, page.revision)?;
                Ok(())
            })),
            &mut token,
        )?;
        {
            let mut inner = owner.borrow_mut();
            inner.environment = Some(environment.clone());
            inner.controller = Some(controller.clone());
            inner.view = Some(view);
            inner.busy = inner.page.is_some();
        }
        incremental::binding(owner)?;
        navigate(owner)
    }
}

unsafe fn respond(
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    bytes: &[u8],
    mime: &str,
    status: i32,
    design: bool,
) -> windows::core::Result<()> {
    unsafe {
        let stream =
            SHCreateMemStream(Some(bytes)).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        respond_stream(env, args, &stream, mime, status, design)
    }
}
unsafe fn respond_stream(
    env: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    stream: &IStream,
    mime: &str,
    status: i32,
    design: bool,
) -> windows::core::Result<()> {
    unsafe {
        let policy = if design {
            "\r\nContent-Security-Policy: script-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'self'; form-action 'none'"
        } else {
            ""
        };
        let response=env.CreateWebResourceResponse(stream,status,&HSTRING::from(if status==200 {"OK"} else {"Unavailable"}),&HSTRING::from(format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff{policy}")))?;
        args.SetResponse(&response)
    }
}

fn capture(owner: &Rc<RefCell<Inner>>) -> Result<(), String> {
    let inner = owner.borrow();
    let revision = inner.page.as_ref().ok_or("No preview document")?.revision;
    if !inner.visible {
        inner.capture_pending.set(true);
        return Ok(());
    }
    if inner.busy || inner.loaded.get() != Some(revision) {
        inner.capture_pending.set(true);
        return Ok(());
    }
    if inner.diagnostics {
        eprintln!(
            "CapturePreview requested: revision {revision}, visible {}, bounds {:?}",
            inner.visible, inner.bounds
        );
    }
    let view = inner.view.as_ref().ok_or("WebView2 is not ready")?;
    if inner.capture_busy.replace(true) {
        inner.capture_pending.set(true);
        return Ok(());
    }
    inner.capture_pending.set(false);
    inner.captures.set(inner.captures.get() + 1);
    let began = std::time::Instant::now();
    unsafe {
        let Some(stream) = SHCreateMemStream(None) else {
            inner.capture_busy.set(false);
            return Err("Unable to allocate capture stream".into());
        };
        let captured = stream.clone();
        let weak = Rc::downgrade(owner);
        let result = view.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                    let png = result.and_then(|()| capture_bytes(&captured));
                    if let Some(owner) = weak.upgrade() {
                        owner.borrow().capture_busy.set(false);
                        telemetry::Telemetry::push(&mut owner.borrow_mut().telemetry.captures, serde_json::json!({"revision":revision,"total_ms":began.elapsed().as_secs_f64()*1000.0,"png_bytes":png.as_ref().map_or(0,|bytes| bytes.len())}));
                        if owner.borrow().diagnostics {eprintln!("CapturePreview completed: revision {revision}, visible {}, success {}",owner.borrow().visible,png.is_ok());}
                        if owner.borrow().closed {
                            return Ok(());
                        }
                        if !owner.borrow().visible {
                            owner.borrow().capture_pending.set(true);
                            return Ok(());
                        }
                        let again = owner.borrow().capture_pending.replace(false);
                        match png {
                            Ok(bytes) => owner.borrow().emit(Event::Capture(revision, bytes)),
                            Err(error) => owner
                                .borrow()
                                .emit(Event::Error(format!("CapturePreview: {error}"))),
                        }
                        if again { let _ = capture(&owner); }
                    }
                    Ok(())
                })),
            )
            .map_err(|e| e.to_string());
        if result.is_err() {
            inner.capture_busy.set(false);
        }
        result
    }
}
