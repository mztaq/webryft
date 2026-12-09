//! STA-only Win32/COM boundary. All objects are !Send and callbacks hold Weak owners.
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
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CapturePreviewCompletedHandler, CoTaskMemPWSTR,
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ExecuteScriptCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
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
            Host(owner).close();
        }
    });
}

type AssetReply = (u64, std::io::Result<(Vec<u8>, &'static str)>);
struct Inner {
    navigation: std::cell::Cell<u64>,
    navigation_revision: std::cell::Cell<u64>,
    diagnostics: bool,
    environment: Option<ICoreWebView2Environment>,
    io: Sender<(u64, std::path::PathBuf, String)>,
    replies: Receiver<AssetReply>,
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
        let _ = self.sender.send(event);
        (self.wake)();
    }
}

/// A child canvas owned by the UI thread. Call `close` in the parent's synchronous
/// window-release hook, before Rune destroys its HWND. No COM object crosses threads.
pub struct Host(Rc<RefCell<Inner>>);
impl Host {
    pub fn attach(
        parent: isize,
        sender: Sender<Event>,
        wake: Arc<dyn Fn() + Send + Sync>,
        data: &std::path::Path,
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
            let (io, requests) = mpsc::channel::<(u64, std::path::PathBuf, String)>();
            let (completed, replies) = mpsc::channel();
            let events = sender.clone();
            let notify = wake.clone();
            std::thread::Builder::new()
                .name("webryft-assets".into())
                .spawn(move || {
                    while let Ok((id, root, url)) = requests.recv() {
                        if completed
                            .send((id, super::assets::read(&root, &url)))
                            .is_err()
                        {
                            break;
                        }
                        let _ = events.send(Event::AssetsReady);
                        notify();
                    }
                })
                .map_err(|e| e.to_string())?;
            let inner = Rc::new(RefCell::new(Inner {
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
                bounds: RECT::default(),
                scale: 1.0,
                visible: false,
                closed: false,
                sender,
                wake,
                _apartment: apartment,
            }));
            let weak = Rc::downgrade(&inner);
            let environment = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |result, env| {
                    let Some(owner) = weak.upgrade() else {
                        return Ok(());
                    };
                    if owner.borrow().closed {
                        return Ok(());
                    }
                    if let Err(e) = result {
                        owner
                            .borrow()
                            .emit(Event::Error(format!("Create environment: {e}")));
                        return Ok(());
                    }
                    let Some(env) = env else {
                        owner
                            .borrow()
                            .emit(Event::Error("WebView2 environment unavailable".into()));
                        return Ok(());
                    };
                    let weak = Rc::downgrade(&owner);
                    let environment = env.clone();
                    let callback = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                        move |result, controller| {
                            let Some(owner) = weak.upgrade() else {
                                if let Some(c) = controller {
                                    let _ = c.Close();
                                }
                                return Ok(());
                            };
                            if let Err(e) = result {
                                owner
                                    .borrow()
                                    .emit(Event::Error(format!("Create controller: {e}")));
                                return Ok(());
                            }
                            let Some(controller) = controller else {
                                return Err(E_FAIL.into());
                            };
                            if owner.borrow().closed {
                                controller.Close()?;
                                return Ok(());
                            }
                            match configure(&owner, &environment, &controller) {
                                Ok(()) => owner.borrow().emit(Event::Ready),
                                Err(e) => owner
                                    .borrow()
                                    .emit(Event::Error(format!("Configure controller: {e}"))),
                            }
                            Ok(())
                        },
                    ));
                    if let Err(e) = env.CreateCoreWebView2Controller(hwnd, &callback) {
                        owner.borrow().emit(Event::Error(e.to_string()));
                    }
                    Ok(())
                },
            ));
            let data = HSTRING::from(data.as_os_str());
            if inner.borrow().diagnostics {
                eprintln!(
                    "WebView2 profile: parameter {data}, override {:?}",
                    std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
                );
            }
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, None, &environment)
                .map_err(|e| e.to_string())?;
            HOSTS.with(|hosts| hosts.borrow_mut().push(Rc::downgrade(&inner)));
            Ok(Self(inner))
        }
    }
    pub fn close(&self) {
        let mut inner = self.0.borrow_mut();
        inner.closed = true;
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
        let rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        unsafe {
            if inner.scale != scale {
                if let Some(c) = &inner.controller {
                    c.cast::<ICoreWebView2Controller3>()
                        .and_then(|c| c.SetRasterizationScale(scale))
                        .map_err(|e| e.to_string())?;
                }
                inner.scale = scale;
            }
            if inner.bounds != rect {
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
        Ok(())
    }
    pub fn load(&self, page: Page) -> Result<(), String> {
        self.0.borrow_mut().page = Some(page);
        unsafe { navigate(&self.0).map_err(|e| e.to_string()) }
    }
    pub fn select(&self, id: usize, revision: u64) -> Result<(), String> {
        self.element_command("select", id, revision)
    }
    pub fn edit_text(&self, id: usize, revision: u64) -> Result<(), String> {
        self.element_command("edit", id, revision)
    }
    fn element_command(&self, operation: &str, id: usize, revision: u64) -> Result<(), String> {
        if let Some(view) = &self.0.borrow().view {
            let json = HSTRING::from(
                serde_json::json!({"revision":revision,"operation":operation,"id":id}).to_string(),
            );
            unsafe {
                view.PostWebMessageAsJson(&json)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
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
                        Ok((bytes, mime)) => respond(env, &args, &bytes, mime, 200, false),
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
        Ok(())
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
        let inner = self.0.borrow();
        if !inner.visible {
            return Err("Website canvas is hidden".into());
        }
        let revision = inner.page.as_ref().ok_or("No preview document")?.revision;
        if inner.diagnostics {
            eprintln!(
                "CapturePreview requested: revision {revision}, visible {}, bounds {:?}",
                inner.visible, inner.bounds
            );
        }
        let view = inner.view.as_ref().ok_or("WebView2 is not ready")?;
        unsafe {
            let stream = SHCreateMemStream(None).ok_or("Unable to allocate capture stream")?;
            let captured = stream.clone();
            let weak = Rc::downgrade(&self.0);
            view.CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                &stream,
                &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                    let png = result.and_then(|()| capture_bytes(&captured));
                    if let Some(owner) = weak.upgrade() {
                        if owner.borrow().diagnostics {eprintln!("CapturePreview completed: revision {revision}, visible {}, success {}",owner.borrow().visible,png.is_ok());}
                        if owner.borrow().closed || !owner.borrow().visible {
                            return Ok(());
                        }
                        match png {
                            Ok(bytes) => owner.borrow().emit(Event::Capture(revision, bytes)),
                            Err(error) => owner
                                .borrow()
                                .emit(Event::Error(format!("CapturePreview: {error}"))),
                        }
                    }
                    Ok(())
                })),
            )
            .map_err(|e| e.to_string())
        }
    }
}
impl Drop for Host {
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
    let inner = owner.borrow();
    let (Some(view), Some(page)) = (&inner.view, &inner.page) else {
        return Ok(());
    };
    unsafe {
        // Disabling the engine also suppresses DOM callbacks installed by the
        // host. Design documents instead block website scripts using a response
        // CSP; ExecuteScript installs the trusted, narrow authoring bridge.
        view.Settings()?.SetIsScriptEnabled(true)?;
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
        settings.SetIsWebMessageEnabled(true)?;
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
                } else if inner.resources.len() < 64 {
                    let root = page.root.clone();
                    let deferral = args.GetDeferral()?;
                    inner.next_resource += 1;
                    let id = inner.next_resource;
                    inner.resources.insert(id, (args, deferral));
                    let _ = inner.io.send((id, root, uri));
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
                    if status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
                        return Ok(());
                    }
                    inner.emit(Event::Error(format!(
                        "Website preview navigation {navigation} failed ({status:?}) at {}",
                        page.url
                    )));
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                view.Source(&mut uri)?;
                if CoTaskMemPWSTR::from(uri).to_string() != page.url {
                    return Ok(());
                }
                if !page.live {
                    let script = include_str!("bridge.js")
                        .replace("__REVISION__", &page.revision.to_string());
                    let weak = Rc::downgrade(&owner);
                    view.ExecuteScript(
                        &HSTRING::from(script),
                        &ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
                            if let Some(owner) = weak.upgrade() {
                                if let Err(error) = result {
                                    owner.borrow().emit(Event::Error(error.to_string()));
                                } else if json != "\"ready\"" {
                                    owner
                                        .borrow()
                                        .emit(Event::Error(format!("Design bridge: {json}")));
                                }
                            }
                            Ok(())
                        })),
                    )?;
                }
                inner.emit(Event::Loaded(page.revision));
                Ok(())
            })),
            &mut token,
        )?;
        let weak = Rc::downgrade(owner);
        view.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let (Some(owner), Some(args)) = (weak.upgrade(), args) else {
                    return Ok(());
                };
                let inner = owner.borrow();
                let Some(page) = &inner.page else {
                    return Ok(());
                };
                if page.live {
                    return Ok(());
                }
                let mut source = PWSTR::null();
                args.Source(&mut source)?;
                let source = CoTaskMemPWSTR::from(source).to_string();
                if source != page.url {
                    return Ok(());
                }
                let mut json = PWSTR::null();
                args.WebMessageAsJson(&mut json)?;
                let json = CoTaskMemPWSTR::from(json).to_string();
                if json.len() <= 1_048_576
                    && let Ok(value) = serde_json::from_str::<serde_json::Value>(&json)
                    && value["revision"].as_u64() == Some(page.revision)
                {
                    inner.emit(Event::Message(value));
                }
                Ok(())
            })),
            &mut token,
        )?;
        {
            let mut inner = owner.borrow_mut();
            inner.environment = Some(environment.clone());
            inner.controller = Some(controller.clone());
            inner.view = Some(view);
        }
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
        let policy = if design {
            "\r\nContent-Security-Policy: script-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'self'; form-action 'none'"
        } else {
            ""
        };
        let response=env.CreateWebResourceResponse(&stream,status,&HSTRING::from(if status==200 {"OK"} else {"Unavailable"}),&HSTRING::from(format!("Content-Type: {mime}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff{policy}")))?;
        args.SetResponse(&response)
    }
}
