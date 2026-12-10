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

fn wait(
    host: &Host,
    events: &mpsc::Receiver<Event>,
    mut predicate: impl FnMut(&Event) -> bool,
) -> Event {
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
    let source = std::fs::read_to_string(root.join("index.html"))
        .unwrap()
        .replace(
            "document.getElementById('live-status')",
            "window.scriptRuns=(window.scriptRuns||0)+1;document.getElementById('live-status')",
        )
        .replace(
            "</body>",
            "<input id=\"persistent\" value=\"initial\"><div style=\"height:2000px\"></div></body>",
        );
    let fixture_source = std::fs::read_to_string(root.join("index.html")).unwrap();
    let html = websmith_html::Html::parse(&source);
    let page = Page {
        root: root.clone(),
        url: super::super::document_url(std::path::Path::new("index.html"), 1).unwrap(),
        html: html.preview().into(),
        revision: 1,
        live: false,
        overrides: BTreeMap::new(),
        source_token: None,
        semantics: None,
        text_delta: None,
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
    // A fallback refresh requested in Code mode waits without waking Chromium,
    // then resumes when the retained website surface becomes visible again.
    let before_capture = host.metrics()["captures"].as_u64().unwrap();
    host.layout([0.0; 4], 1.0, false).unwrap();
    assert_eq!(
        evaluate(&host, &events, "innerWidth"),
        1000,
        "hiding the browser resized its retained viewport"
    );
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, false).unwrap();
    host.capture().unwrap();
    assert_eq!(host.metrics()["captures"].as_u64(), Some(before_capture));
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, true).unwrap();
    let Event::Capture(1, resumed) = wait(&host, &events, |e| matches!(e, Event::Capture(1, _)))
    else {
        unreachable!()
    };
    assert!(resumed.starts_with(b"\x89PNG\r\n\x1a\n"));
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
    let restored = Instant::now() + Duration::from_secs(5);
    while evaluate(&host, &events, "innerWidth") != 1000 {
        assert!(
            Instant::now() < restored,
            "Viewport did not return from 2x rasterization"
        );
        std::thread::sleep(Duration::from_millis(5));
    }

    std::fs::write(
        artifacts.join("browser-evidence.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    // An unsaved stylesheet is served from memory, without changing the fixture.
    let before = evaluate(
        &host,
        &events,
        "window.savedRoot=document.documentElement;window.savedHeading=document.getElementById('headline');document.getElementById('persistent').value='draft';document.getElementById('persistent').focus({preventScroll:true});document.getElementById('persistent').setSelectionRange(1,3);scrollTo(0,200);({scroll:scrollY})",
    );
    let mut page = page;
    page.revision = 2;
    page.html = page
        .html
        .replace(
            "href=\"styles/site.css\"",
            "href=\"styles/site.css?revision=asset-v2\"",
        )
        .into();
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
    let retained = evaluate(
        &host,
        &events,
        "({root:window.savedRoot===document.documentElement,heading:window.savedHeading===document.getElementById('headline'),value:document.getElementById('persistent').value,caret:[document.activeElement.selectionStart,document.activeElement.selectionEnd],scroll:scrollY,agent:typeof globalThis.__webryftAgent,binding:typeof globalThis.__webryft_emit})",
    );
    assert_eq!(retained["root"], true);
    assert_eq!(retained["heading"], true);
    assert_eq!(retained["value"], "draft");
    assert_eq!(retained["caret"], serde_json::json!([1, 3]));
    assert!(before["scroll"].as_f64().unwrap() > 0.0);
    assert_eq!(
        retained["scroll"], before["scroll"],
        "CSS synchronization moved the viewport"
    );
    assert_eq!(retained["agent"], "undefined");
    assert_eq!(retained["binding"], "undefined");
    page.live = true;
    page.html = source.clone().into();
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
    evaluate(
        &host,
        &events,
        "window.liveRoot=document.documentElement;document.getElementById('persistent').value='live draft';true",
    );
    // Cancelled older loads can complete after a new Page is queued. Only the
    // latest navigation/revision pair may report a load or a failure.
    for revision in 4..=12 {
        page.revision = revision;
        page.url =
            super::super::document_url(std::path::Path::new("index.html"), revision).unwrap();
        page.html = source
            .replace(
                "A closer look at our coast.",
                &format!("Revision {revision}"),
            )
            .into();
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
    let live = evaluate(
        &host,
        &events,
        "({root:window.liveRoot===document.documentElement,runs:window.scriptRuns,status:document.getElementById('live-status').textContent,value:document.getElementById('persistent').value,agent:typeof globalThis.__webryftAgent,binding:typeof globalThis.__webryft_emit})",
    );
    assert_eq!(live["root"], true);
    assert_eq!(live["runs"], 1);
    assert_eq!(live["status"], "Live site ready");
    assert_eq!(live["value"], "live draft");
    assert_eq!(live["agent"], "undefined");
    assert_eq!(live["binding"], "undefined");
    host.activate(false).unwrap();
    assert!(host.ready(2));
    assert_eq!(
        evaluate(
            &host,
            &events,
            "document.getElementById('persistent').value"
        ),
        "draft"
    );
    host.activate(true).unwrap();
    assert!(host.ready(12));
    assert_eq!(
        evaluate(
            &host,
            &events,
            "document.getElementById('persistent').value"
        ),
        "live draft"
    );
    assert_eq!(host.metrics()["navigations"], 2);
    assert_eq!(host.metrics()["shared_environment"], true);
    // Keep typing after an input event was submitted but before its source echo
    // arrives. That older echo must preserve the newer draft and native caret.
    host.activate(false).unwrap();
    host.edit_text(id, 2).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while evaluate(
        &host,
        &events,
        "document.getElementById('headline').isContentEditable",
    ) != true
    {
        assert!(Instant::now() < deadline, "Draft editor did not activate");
    }
    host.evaluate(30, "const n=document.getElementById('headline');n.textContent='First draft';n.dispatchEvent(new InputEvent('input',{bubbles:true}));").unwrap();
    wait(
        &host,
        &events,
        |e| matches!(e, Event::Message(v) if v["operation"]=="text" && v["value"]=="First draft"),
    );
    evaluate(
        &host,
        &events,
        "(()=>{const n=document.getElementById('headline');n.textContent='Second draft';const r=document.createRange();r.setStart(n.firstChild,3);r.collapse(true);getSelection().removeAllRanges();getSelection().addRange(r);return n.textContent})()",
    );
    let mut draft_page = Page {
        live: false,
        revision: 13,
        html: websmith_html::Html::parse(
            &source.replace("A closer look at our coast.", "First draft"),
        )
        .preview()
        .into(),
        ..page.clone()
    };
    host.load(draft_page.clone()).unwrap();
    let mut loaded = false;
    let mut republished = false;
    wait(&host, &events, |e| {
        loaded |= matches!(e, Event::Loaded(13));
        republished |= matches!(e, Event::Message(v) if v["operation"]=="text" && v["revision"]==13 && v["value"]=="Second draft");
        loaded && republished
    });
    let draft = evaluate(
        &host,
        &events,
        "({text:document.getElementById('headline').textContent,editing:document.getElementById('headline').isContentEditable,caret:getSelection().anchorOffset})",
    );
    assert_eq!(draft["text"], "Second draft");
    assert_eq!(draft["editing"], true);
    assert_eq!(draft["caret"], 3);
    host.commit_text(13).unwrap();
    draft_page.revision = 14;
    draft_page.html =
        websmith_html::Html::parse(&source.replace("A closer look at our coast.", "Second draft"))
            .preview()
            .into();
    host.load(draft_page).unwrap();
    let mut loaded = false;
    let mut committed = false;
    wait(&host, &events, |e| {
        loaded |= matches!(e, Event::Loaded(14));
        committed |=
            matches!(e, Event::Message(v) if v["operation"]=="committed" && v["revision"]==14);
        loaded && committed
    });
    assert_eq!(
        evaluate(
            &host,
            &events,
            "document.getElementById('headline').isContentEditable"
        ),
        false
    );
    assert_eq!(evaluate(&host, &events, "getSelection().anchorOffset"), 3);
    assert_eq!(host.metrics()["navigations"], 2);
    assert_eq!(
        std::fs::read_to_string(root.join("index.html")).unwrap(),
        fixture_source
    );
    // Code retains the current family without briefly showing Design. A new
    // Live script must still wait while that retained controller is hidden.
    host.activate(true).unwrap();
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, false).unwrap();
    let mut script_page = page;
    script_page.revision = 15;
    script_page.html = source
        .replace(
            "window.scriptRuns=(window.scriptRuns||0)+1;",
            "window.scriptRuns=(window.scriptRuns||0)+10;",
        )
        .into();
    host.prepare(script_page).unwrap();
    assert_eq!(evaluate(&host, &events, "window.scriptRuns"), 1);
    assert_eq!(host.metrics()["navigations"], 2);
    host.layout([0.0, 0.0, 1000.0, 760.0], 1.0, true).unwrap();
    wait(&host, &events, |e| matches!(e, Event::Loaded(15)));
    assert_eq!(evaluate(&host, &events, "window.scriptRuns"), 10);
    assert_eq!(host.metrics()["navigations"], 3);
    image_resources_load_completely(&host, &events);
    bounded_source_updates(&host, &events, &root);
    host.close();
}

fn image_resources_load_completely(host: &Host, events: &mpsc::Receiver<Event>) {
    let directory = tempfile::tempdir().unwrap();
    let mut source = String::from("<!doctype html><html><body>");
    for index in 0..96 {
        std::fs::write(directory.path().join(format!("image-{index}.svg")),
            "<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='#24685e'/></svg>").unwrap();
        source.push_str(&format!(
            "<img src='image-{index}.svg' alt='Coast {index}'>"
        ));
    }
    source.push_str("</body></html>");
    host.load(Page {
        root: directory.path().canonicalize().unwrap(),
        url: crate::document_url(std::path::Path::new("gallery.html"), 16).unwrap(),
        html: websmith_html::Html::parse(&source).preview().into(),
        revision: 16,
        live: false,
        overrides: BTreeMap::new(),
        source_token: None,
        semantics: None,
        text_delta: None,
    })
    .unwrap();
    wait(host, events, |e| matches!(e, Event::Loaded(16)));
    assert_eq!(
        evaluate(
            host,
            events,
            "[...document.images].filter(image=>image.complete&&image.naturalWidth===16).length"
        ),
        96,
        "bounded resource loading dropped valid images"
    );
}

fn bounded_source_updates(host: &Host, events: &mpsc::Receiver<Event>, root: &std::path::Path) {
    let output = std::env::var_os("WEBRYFT_BENCHMARK_OUTPUT");
    let sizes = if output.is_some() {
        vec![
            10 * 1024,
            100 * 1024,
            1024 * 1024,
            5 * 1024 * 1024,
            16 * 1024 * 1024,
        ]
    } else {
        vec![10 * 1024]
    };
    let mut results = vec![];
    let mut revision = 100;
    for (bytes, live) in sizes
        .into_iter()
        .flat_map(|bytes| [(bytes, false), (bytes, true)])
    {
        let mut source="<!doctype html><html><head><meta charset='utf-8'></head><body><h1 id='target'>Coast</h1>".to_owned();
        let paragraph = format!("<p>{}</p>", "Marine fieldwork. ".repeat(64));
        while source.len() + paragraph.len() + 14 < bytes {
            source.push_str(&paragraph);
        }
        source.push_str("</body></html>");
        let mut model = websmith_html::Html::parse(&source);
        let semantics = Arc::new(crate::Semantics::new(&source));
        let mut page = Page {
            root: root.to_owned(),
            url: crate::document_url(std::path::Path::new("performance.html"), revision).unwrap(),
            html: model.preview().into(),
            revision,
            live,
            overrides: BTreeMap::new(),
            source_token: Some(model.source.identity()),
            semantics: Some(semantics),
            text_delta: None,
        };
        let startup = Instant::now();
        host.load(page.clone()).unwrap();
        wait(
            host,
            events,
            |e| matches!(e,Event::Loaded(r)if *r==revision),
        );
        let startup_ms = startup.elapsed().as_secs_f64() * 1000.0;
        let navigations = host.metrics()["navigations"].clone();
        let n = if output.is_some() { 31 } else { 3 };
        let mut samples = vec![];
        for step in 0..n {
            let value = format!("Coast {step} &amp; sea");
            let next = source.replace(">Coast</h1>", &format!(">{value}</h1>"));
            let began = Instant::now();
            let updated = model.reparse(next.into());
            let delta = updated
                .change
                .as_ref()
                .expect("Data-only edit must be incremental");
            revision += 1;
            page.revision = revision;
            page.html = updated.preview().into();
            page.source_token = Some(updated.source.identity());
            page.text_delta = Some(crate::TextDelta {
                base: delta.base,
                node: delta.node,
                tag: delta.tag.clone(),
                original_id: delta.original_id.clone(),
                value: delta.value.clone(),
            });
            let preparation_ms = began.elapsed().as_secs_f64() * 1000.0;
            let began = Instant::now();
            host.load(page.clone()).unwrap();
            wait(
                host,
                events,
                |e| matches!(e,Event::Loaded(r)if *r==revision),
            );
            let ready_ms = began.elapsed().as_secs_f64() * 1000.0;
            let metrics = host.metrics();
            let ipc = metrics[if live { "live" } else { "design" }]["ipc"]
                .as_array()
                .or_else(|| metrics["ipc"].as_array())
                .and_then(|v| v.last())
                .cloned();
            samples.push(
                serde_json::json!({"preparation_ms":preparation_ms,"ready_ms":ready_ms,"ipc":ipc}),
            );
            assert_eq!(
                evaluate(
                    host,
                    events,
                    "document.getElementById('target').textContent"
                ),
                format!("Coast {step} & sea")
            );
            model = updated;
        }
        assert_eq!(host.metrics()["navigations"], navigations);
        // A runtime-mutated target must reject a leaf delta before changing its
        // revision, then recover through the exact same full-source revision.
        evaluate(
            host,
            events,
            "document.getElementById('target').innerHTML='<b>runtime</b>';true",
        );
        let updated = model.reparse(source.clone().into());
        let delta = updated.change.as_ref().unwrap();
        revision += 1;
        page.revision = revision;
        page.html = updated.preview().into();
        page.source_token = Some(updated.source.identity());
        page.text_delta = Some(crate::TextDelta {
            base: delta.base,
            node: delta.node,
            tag: delta.tag.clone(),
            original_id: delta.original_id.clone(),
            value: delta.value.clone(),
        });
        host.load(page.clone()).unwrap();
        wait(
            host,
            events,
            |e| matches!(e,Event::Loaded(r)if *r==revision),
        );
        assert_eq!(
            evaluate(
                host,
                events,
                "document.getElementById('target').textContent"
            ),
            "Coast"
        );
        // An unchanged source/CSS revision sends neither HTML nor a leaf delta.
        revision += 1;
        page.revision = revision;
        page.text_delta = None;
        host.load(page).unwrap();
        wait(
            host,
            events,
            |e| matches!(e,Event::Loaded(r)if *r==revision),
        );
        assert_eq!(host.metrics()["navigations"], navigations);
        results.push(serde_json::json!({"bytes":source.len(),"n":n,"startup_ms":startup_ms,"samples":samples,"metrics":host.metrics()}));
        revision += 1;
    }
    if let Some(output) = output {
        std::fs::write(output,serde_json::to_vec_pretty(&serde_json::json!({"scope":"Actual WebView2, warm environment, 5ms test message-pump sleep; readiness excludes child presentation. No Rune editor/rendering overhead in this component workload.","results":results})).unwrap()).unwrap();
    }
}
