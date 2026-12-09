//! Isolated-world DOM reconciliation and a context-fenced native binding.
use super::*;
use serde_json::{Value, json};
use webview2_com::{
    CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
};

pub(super) fn failed(owner: &Rc<RefCell<Inner>>, message: String) {
    let mut inner = owner.borrow_mut();
    // An unsuccessful patch must not wedge the latest queued revision. The
    // next edit or explicit refresh can safely recover with a full navigation.
    inner.busy = false;
    inner.world.set(None);
    inner.loaded.set(None);
    inner.emit(Event::Error(message));
    if inner.queued.is_some() {
        inner.emit(Event::AssetsReady);
    }
}

fn protocol(
    owner: &Rc<RefCell<Inner>>,
    method: &str,
    params: Value,
    done: impl Fn(&Rc<RefCell<Inner>>, Value) -> windows::core::Result<()> + 'static,
) -> windows::core::Result<()> {
    let view = owner.borrow().view.clone().ok_or(E_FAIL)?;
    let revision = owner.borrow().page.as_ref().map(|page| page.revision);
    let weak = Rc::downgrade(owner);
    let result = unsafe {
        view.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &HSTRING::from(params.to_string()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                let Some(owner) = weak.upgrade() else {
                    return Ok(());
                };
                if owner.borrow().closed
                    || owner.borrow().page.as_ref().map(|page| page.revision) != revision
                {
                    return Ok(());
                }
                match result {
                    Ok(()) => match serde_json::from_str::<Value>(&json) {
                        Ok(value) if value.get("exceptionDetails").is_none() => {
                            if let Err(error) = done(&owner, value) {
                                failed(&owner, format!("Browser protocol continuation: {error}"));
                            }
                        }
                        Ok(value) => failed(
                            &owner,
                            format!("Isolated DOM script: {}", value["exceptionDetails"]),
                        ),
                        Err(e) => failed(&owner, format!("Invalid browser acknowledgement: {e}")),
                    },
                    Err(e) => failed(&owner, format!("Browser protocol: {e}")),
                }
                Ok(())
            })),
        )
    };
    if let Err(error) = &result {
        failed(owner, format!("Browser protocol request: {error}"));
    }
    result
}
pub(super) fn binding(owner: &Rc<RefCell<Inner>>) -> windows::core::Result<()> {
    let view = owner.borrow().view.clone().ok_or(E_FAIL)?;
    let weak = Rc::downgrade(owner);
    unsafe {
        let receiver =
            view.GetDevToolsProtocolEventReceiver(&HSTRING::from("Runtime.bindingCalled"))?;
        let mut token = 0;
        receiver.add_DevToolsProtocolEventReceived(
            &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let (Some(owner), Some(args)) = (weak.upgrade(), args) else {
                    return Ok(());
                };
                let mut raw = PWSTR::null();
                args.ParameterObjectAsJson(&mut raw)?;
                let raw = CoTaskMemPWSTR::from(raw).to_string();
                if raw.len() > 1_048_576 {
                    return Ok(());
                }
                let Ok(event) = serde_json::from_str::<Value>(&raw) else {
                    return Ok(());
                };
                let inner = owner.borrow();
                if inner.closed
                    || inner.live
                    || inner.live != inner.active.get()
                    || event["name"] != "__webryft_emit"
                    || event["executionContextId"].as_i64() != inner.world.get()
                {
                    return Ok(());
                }
                let Some(page) = &inner.page else {
                    return Ok(());
                };
                let Some(payload) = event["payload"].as_str() else {
                    return Ok(());
                };
                let Ok(batch) = serde_json::from_str::<Value>(payload) else {
                    return Ok(());
                };
                if batch["revision"].as_u64() != Some(page.revision) {
                    return Ok(());
                }
                let Some(events) = batch["events"].as_array().filter(|e| e.len() <= 32) else {
                    return Ok(());
                };
                for value in events {
                    if !matches!(
                        value["operation"].as_str(),
                        Some("select" | "text" | "context" | "editing" | "committed")
                    ) {
                        continue;
                    }
                    let mut value = value.clone();
                    value["revision"] = batch["revision"].clone();
                    let _ = inner.sender.send(Event::Message(value));
                }
                (inner.wake)();
                Ok(())
            })),
            &mut token,
        )?;
        owner.borrow_mut().binding_receiver = Some(receiver);
    }
    Ok(())
}
fn finish(owner: &Rc<RefCell<Inner>>, revision: u64) {
    let mut inner = owner.borrow_mut();
    if inner.page.as_ref().is_none_or(|p| p.revision != revision) {
        return;
    }
    inner.busy = false;
    inner.emit(Event::Loaded(revision));
    if inner.queued.is_some() {
        inner.emit(Event::AssetsReady);
    }
}
pub(super) fn installed(owner: &Rc<RefCell<Inner>>, revision: u64) -> windows::core::Result<()> {
    protocol(
        owner,
        "Page.getFrameTree",
        json!({}),
        move |owner, value| {
            if owner
                .borrow()
                .page
                .as_ref()
                .is_none_or(|p| p.revision != revision)
            {
                return Ok(());
            }
            let frame = value["frameTree"]["frame"]["id"].as_str().ok_or(E_FAIL)?;
            protocol(
                owner,
                "Page.createIsolatedWorld",
                json!({"frameId":frame,"worldName":"Webryft authoring","grantUniveralAccess":false}),
                move |owner, value| {
                    let context = value["executionContextId"].as_i64().ok_or(E_FAIL)?;
                    owner.borrow().world.set(Some(context));
                    protocol(
                        owner,
                        "Runtime.addBinding",
                        json!({"name":"__webryft_emit","executionContextId":context}),
                        move |owner, _| {
                            let initial =
                                json!({"revision":revision,"live":owner.borrow().live,"html":owner.borrow().page.as_ref().map(|p|&p.html)}).to_string();
                            let script = format!(
                                "{};\n{}",
                                include_str!(
                                    "../../../../assets/vendor/morphdom/morphdom-umd.min.js"
                                ),
                                include_str!("../incremental.js").replace("__INITIAL__", &initial)
                            );
                            protocol(
                                owner,
                                "Runtime.evaluate",
                                json!({"expression":script,"contextId":context,"returnByValue":true}),
                                move |owner, value| {
                                    if value["result"]["value"] != "ready" {
                                        failed(
                                            owner,
                                            "Isolated authoring world did not initialize".into(),
                                        );
                                    } else {
                                        finish(owner, revision);
                                    }
                                    Ok(())
                                },
                            )
                        },
                    )
                },
            )
        },
    )
}
fn fragments(html: &str, tag: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut start = 0;
    let mut result = vec![];
    while let Some(at) = lower[start..].find(&format!("<{tag}")) {
        let at = start + at;
        let end = if tag == "script" {
            lower[at..].find("</script>").map(|n| at + n + 9)
        } else {
            lower[at..].find('>').map(|n| at + n + 1)
        }
        .unwrap_or(html.len());
        result.push(html[at..end].to_owned());
        start = end;
        if start == html.len() {
            break;
        }
    }
    result
}
pub(super) fn same_document(a: &Page, b: &Page) -> bool {
    a.root == b.root
        && a.live == b.live
        && a.url.split('?').next() == b.url.split('?').next()
        && (!a.live || fragments(&a.html, "script") == fragments(&b.html, "script"))
        && fragments(&a.html, "base") == fragments(&b.html, "base")
        && fragments(&a.html, "meta") == fragments(&b.html, "meta")
}
pub(super) fn load(owner: &Rc<RefCell<Inner>>, mut page: Page) -> Result<(), String> {
    let mut inner = owner.borrow_mut();
    inner.loads += 1;
    if inner.busy {
        inner.queued = Some(page);
        return Ok(());
    }
    if inner.live
        && (!inner.active.get() || !inner.visible)
        && inner
            .page
            .as_ref()
            .is_none_or(|old| !same_document(old, &page))
    {
        inner.queued = Some(page);
        return Ok(());
    }
    let patch = inner.world.get().zip(inner.loaded.get()).filter(|_| {
        inner
            .page
            .as_ref()
            .is_some_and(|old| same_document(old, &page))
    });
    if let Some((context, base)) = patch {
        let previous = inner.page.as_ref().expect("loaded page");
        page.url = previous.url.clone();
        let message = json!({"revision":page.revision,"baseRevision":base,"html":page.html,"cssChanged":page.overrides!=previous.overrides});
        let revision = page.revision;
        inner.page = Some(page);
        inner.busy = true;
        inner.patches += 1;
        drop(inner);
        protocol(owner,"Runtime.evaluate",json!({"expression":format!("__webryftAgent.apply({message})"),"contextId":context,"returnByValue":true,"awaitPromise":true}),move|owner,value|{
            if value["result"]["value"]["revision"].as_u64()==Some(revision){owner.borrow().dom_ms.set(value["result"]["value"]["domMs"].as_f64());finish(owner,revision);}
            else{owner.borrow().emit(Event::Error("DOM patch acknowledgement did not match its revision".into()));}Ok(())
        }).map_err(|e|e.to_string())
    } else {
        inner.page = Some(page);
        inner.world.set(None);
        inner.loaded.set(None);
        inner.busy = inner.view.is_some();
        drop(inner);
        unsafe { navigate(owner).map_err(|e| e.to_string()) }
    }
}
pub(super) fn flush(owner: &Rc<RefCell<Inner>>) -> Result<(), String> {
    let page = {
        let mut inner = owner.borrow_mut();
        if inner.busy {
            None
        } else {
            inner.queued.take()
        }
    };
    if let Some(page) = page {
        load(owner, page)?;
    }
    Ok(())
}
pub(super) fn command(
    owner: &Rc<RefCell<Inner>>,
    operation: &str,
    id: usize,
    revision: u64,
) -> Result<(), String> {
    let Some(context) = owner.borrow().world.get() else {
        return Ok(());
    };
    protocol(owner,"Runtime.evaluate",json!({"expression":format!("__webryftAgent.command({})",json!({"operation":operation,"id":id,"revision":revision})),"contextId":context,"returnByValue":true}),|_,_|Ok(())).map_err(|e|e.to_string())
}
