//! Tests pump a real STA and Chromium, never a mocked browser. No production nested loop.
use super::*;
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::HINSTANCE, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
    },
    core::w,
};

struct Window(HWND);
unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
impl Window {
    fn new() -> Self {
        unsafe {
            let instance = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: w!("WebryftBrowserTest"),
                ..Default::default()
            };
            RegisterClassW(&class);
            Self(
                CreateWindowExW(
                    Default::default(),
                    class.lpszClassName,
                    w!("Webryft native authoring test"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    0,
                    0,
                    1040,
                    820,
                    None,
                    None,
                    Some(instance),
                    None,
                )
                .unwrap(),
            )
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn wait(host: &Host, events: &mpsc::Receiver<Event>, predicate: impl Fn(&Event) -> bool) -> Event {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        while let Ok(event) = events.try_recv() {
            match &event {
                Event::Capture(_, bytes) => {
                    eprintln!("native event: capture {} bytes", bytes.len())
                }
                Event::Message(value) => eprintln!("native message: {}", value["operation"]),
                Event::AssetsReady => {}
                _ => eprintln!("native event: {event:?}"),
            }
            if let Event::Error(error) = &event {
                panic!("WebView2: {error}");
            }
            if matches!(event, Event::AssetsReady) {
                host.drain_resources().unwrap();
            }
            if predicate(&event) {
                return event;
            }
        }
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for actual WebView2 event"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn evaluate(host: &Host, events: &mpsc::Receiver<Event>, script: &str) -> serde_json::Value {
    host.evaluate(1, script).unwrap();
    if let Event::Script(_, json) = wait(host, events, |e| matches!(e, Event::Script(1, _))) {
        serde_json::from_str(&json).unwrap()
    } else {
        unreachable!()
    }
}

#[test]
fn real_webview_renders_local_site_and_design_edits_without_running_site_scripts() {
    let window = Window::new();
    let profile = tempfile::tempdir().unwrap();
    let (sender, events) = mpsc::channel();
    let host = Host::attach(window.0.0 as isize, sender, Arc::new(|| {}), profile.path()).unwrap();
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, true).unwrap();
    wait(&host, &events, |e| matches!(e, Event::Ready));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/igcse-site")
        .canonicalize()
        .unwrap();
    let source = std::fs::read_to_string(root.join("index.html")).unwrap();
    let html = websmith_html::Html::parse(&source);
    let page = Page {
        root: root.clone(),
        url: super::super::document_url(std::path::Path::new("index.html"), 1).unwrap(),
        html: html.preview(),
        revision: 1,
        live: false,
        overrides: BTreeMap::new(),
    };
    host.load(page.clone()).unwrap();
    wait(&host, &events, |e| matches!(e, Event::Loaded(1)));
    let evidence = evaluate(
        &host,
        &events,
        "({title:document.title, charset:document.characterSet, color:getComputedStyle(document.body).color, image:document.querySelector('img').naturalWidth, status:document.getElementById('live-status').textContent, rowspan:document.querySelector('[rowspan]').rowSpan, colspan:document.querySelector('[colspan]').colSpan, controls:document.querySelector('video').controls})",
    );
    assert_eq!(evidence["title"], "Bay Marine Centre | Explore the coast");
    assert_eq!(evidence["color"], "rgb(21, 60, 67)");
    assert_eq!(evidence["image"], 960);
    assert_eq!(evidence["status"], "Website preview");
    assert_eq!(evidence["rowspan"], 2);
    assert_eq!(evidence["colspan"], 3);
    assert_eq!(evidence["controls"], true);
    host.evaluate(
        2,
        "document.getElementById('headline').dispatchEvent(new MouseEvent('click',{bubbles:true}))",
    )
    .unwrap();
    let selection = wait(
        &host,
        &events,
        |e| matches!(e,Event::Message(v) if v["operation"]=="select"),
    );
    let Event::Message(selection) = selection else {
        unreachable!()
    };
    let id = selection["id"].as_u64().unwrap() as usize;
    assert_eq!(html.elements[id].attributes["id"], "headline");
    host.evaluate(21, "document.getElementById('headline').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,clientX:120,clientY:80}))").unwrap();
    let Event::Message(context) = wait(
        &host,
        &events,
        |e| matches!(e, Event::Message(v) if v["operation"] == "context"),
    ) else {
        unreachable!()
    };
    assert_eq!(context["id"], id);
    assert_eq!(context["x"], 120);
    assert_eq!(context["y"], 80);
    host.edit_text(id, 1).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while evaluate(
        &host,
        &events,
        "document.getElementById('headline').isContentEditable",
    ) != true
    {
        assert!(
            Instant::now() < deadline,
            "Context edit command did not reach the real browser"
        );
    }
    host.evaluate(3,"(()=>{const e=document.getElementById('headline');e.dispatchEvent(new MouseEvent('dblclick',{bubbles:true}));e.textContent='Coastal science & discovery';e.dispatchEvent(new FocusEvent('focusout',{bubbles:true}));})()").unwrap();
    let Event::Message(edit) = wait(
        &host,
        &events,
        |e| matches!(e,Event::Message(v) if v["operation"]=="text"),
    ) else {
        unreachable!()
    };
    let patch = html.text(id, edit["value"].as_str().unwrap()).unwrap();
    let mut edited = source.clone();
    edited.replace_range(patch.range, &patch.replacement);
    assert_eq!(
        edited,
        source.replace(
            "A closer look at our coast.",
            "Coastal science &amp; discovery"
        )
    );
    host.capture().unwrap();
    let Event::Capture(_, png) = wait(&host, &events, |e| matches!(e, Event::Capture(_, _))) else {
        unreachable!()
    };
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n") && png.len() > 10_000);
    let artifacts =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../experimental/rune/artifacts/native");
    std::fs::create_dir_all(&artifacts).unwrap();
    std::fs::write(artifacts.join("design-browser.png"), png).unwrap();
    // Match Rune's device-pixel bounds and rasterization scale at 200% DPI.
    unsafe {
        SetWindowPos(window.0, None, 0, 0, 1240, 860, SWP_NOMOVE | SWP_NOZORDER).unwrap();
    }
    host.layout([0.0, 0.0, 600.0, 400.0], 2.0, true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while evaluate(&host, &events, "innerWidth") != 600 {
        assert!(
            Instant::now() < deadline,
            "Browser CSS viewport did not follow Rune's 2x scale"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    host.capture().unwrap();
    let Event::Capture(_, png) = wait(&host, &events, |e| matches!(e, Event::Capture(_, _))) else {
        unreachable!()
    };
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 1200);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 800);
    std::fs::write(artifacts.join("design-browser-2x.png"), png).unwrap();
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, true).unwrap();
    std::fs::write(
        artifacts.join("browser-evidence.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    // An unsaved stylesheet is served from memory, without changing the fixture.
    let mut page = page;
    page.revision = 2;
    page.html = page.html.replace(
        "href=\"styles/site.css\"",
        "href=\"styles/site.css?revision=asset-v2\"",
    );
    page.url = super::super::document_url(std::path::Path::new("index.html"), 2).unwrap();
    page.overrides.insert(
        "https://webryft.local/styles/site.css".into(),
        "body {color: rgb(1, 2, 3)}".into(),
    );
    host.load(page.clone()).unwrap();
    wait(&host, &events, |e| matches!(e, Event::Loaded(2)));
    assert_eq!(
        evaluate(&host, &events, "getComputedStyle(document.body).color"),
        "rgb(1, 2, 3)"
    );
    page.live = true;
    page.html = source.clone();
    page.revision = 3;
    page.url = super::super::document_url(std::path::Path::new("index.html"), 3).unwrap();
    host.load(page.clone()).unwrap();
    wait(&host, &events, |e| matches!(e, Event::Loaded(3)));
    assert_eq!(
        evaluate(
            &host,
            &events,
            "document.getElementById('live-status').textContent"
        ),
        "Live site ready"
    );
    // Cancelled older loads can complete after a new Page is queued. Only the
    // latest navigation/revision pair may report a load or a failure.
    for revision in 4..=12 {
        page.revision = revision;
        page.url =
            super::super::document_url(std::path::Path::new("index.html"), revision).unwrap();
        page.html = source.replace(
            "A closer look at our coast.",
            &format!("Revision {revision}"),
        );
        host.load(page.clone()).unwrap();
    }
    wait(&host, &events, |e| matches!(e, Event::Loaded(12)));
    assert_eq!(
        evaluate(
            &host,
            &events,
            "document.getElementById('headline').textContent"
        ),
        "Revision 12"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("index.html")).unwrap(),
        source
    );
    host.close();
}
