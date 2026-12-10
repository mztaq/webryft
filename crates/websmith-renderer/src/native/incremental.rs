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
    let began = std::time::Instant::now();
    let encoded = params.to_string();
    let serialization_ms = began.elapsed().as_secs_f64() * 1000.0;
    let conversion = std::time::Instant::now();
    let argument = HSTRING::from(encoded.as_str());
    let conversion_ms = conversion.elapsed().as_secs_f64() * 1000.0;
    let bytes = encoded.len();
    let method_name = method.to_owned();
    let weak = Rc::downgrade(owner);
    let result = unsafe {
        view.CallDevToolsProtocolMethod(
            &HSTRING::from(method),
            &argument,
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
                let Some(owner) = weak.upgrade() else {
                    return Ok(());
                };
                if owner.borrow().closed
                    || owner.borrow().page.as_ref().map(|page| page.revision) != revision
                {
                    return Ok(());
                }
                telemetry::Telemetry::push(&mut owner.borrow_mut().telemetry.ipc, json!({"method":method_name,"revision":revision,"utf8_bytes":bytes,"serialization_ms":serialization_ms,"conversion_ms":conversion_ms,"roundtrip_ms":began.elapsed().as_secs_f64()*1000.0}));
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
    let capture = inner.queued.is_none()
        && !inner.capture_busy.get()
        && inner.capture_pending.replace(false)
        && inner.visible;
    drop(inner);
    if capture {
        let _ = super::capture(owner);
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
pub(super) fn same_document(a: &Page, b: &Page) -> bool {
    a.root == b.root
        && a.live == b.live
        && a.url.split('?').next() == b.url.split('?').next()
        && match (&a.semantics, &b.semantics) {
            (Some(left), Some(right)) => crate::Semantics::compatible(left, right, a.live),
            _ => crate::Semantics::compatible(
                &std::sync::Arc::new(crate::Semantics::new(&a.html)),
                &std::sync::Arc::new(crate::Semantics::new(&b.html)),
                a.live,
            ),
        }
}
fn message(previous: &Page, next: &Page, base: u64, full: bool) -> Value {
    let mut changed = std::collections::BTreeSet::new();
    for url in previous.overrides.keys().chain(next.overrides.keys()) {
        if previous.overrides.get(url) != next.overrides.get(url) {
            changed.insert(url);
        }
    }
    let css =
        if changed.len() > 256 || changed.iter().map(|url| url.len()).sum::<usize>() > 64 * 1024 {
            json!(true)
        } else {
            json!(changed)
        };
    let mut value = json!({"revision":next.revision,"baseRevision":base,"cssChanged":css});
    if !full && previous.source_token.is_some() && previous.source_token == next.source_token {
        return value;
    }
    if !full
        && let Some(delta) = &next.text_delta
        && previous.source_token == Some(delta.base)
        && delta.value.len() <= 64 * 1024
        && (!next.live || delta.original_id.is_some())
    {
        value["text"] =
            json!({"node":delta.node,"tag":delta.tag,"id":delta.original_id,"value":delta.value});
    } else {
        value["html"] = json!(next.html);
    }
    value
}
fn apply(
    owner: &Rc<RefCell<Inner>>,
    context: i64,
    message: Value,
    fallback: bool,
) -> windows::core::Result<()> {
    let revision = message["revision"].as_u64().ok_or(E_FAIL)?;
    let base = message["baseRevision"].as_u64().ok_or(E_FAIL)?;
    let css_changed = message["cssChanged"].clone();
    protocol(
        owner,
        "Runtime.evaluate",
        json!({"expression":format!("__webryftAgent.apply({message})"),"contextId":context,"returnByValue":true,"awaitPromise":true}),
        move |owner, value| {
            if fallback && value["result"]["value"]["needsFull"] == true {
                let page = owner.borrow().page.clone().ok_or(E_FAIL)?;
                return apply(
                    owner,
                    context,
                    json!({"revision":revision,"baseRevision":base,"cssChanged":css_changed,"html":page.html}),
                    false,
                );
            }
            if value["result"]["value"]["revision"].as_u64() == Some(revision) {
                owner
                    .borrow()
                    .dom_ms
                    .set(value["result"]["value"]["domMs"].as_f64());
                finish(owner, revision);
            } else {
                failed(
                    owner,
                    "DOM patch acknowledgement did not match its revision".into(),
                );
            }
            Ok(())
        },
    )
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
        let message = message(previous, &page, base, false);
        inner.page = Some(page);
        inner.busy = true;
        inner.patches += 1;
        drop(inner);
        apply(owner, context, message, true).map_err(|e| e.to_string())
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
pub(super) fn probe(owner: &Rc<RefCell<Inner>>, context: i64, id: u32) -> Result<(), String> {
    protocol(owner,"Runtime.evaluate",json!({"expression":format!("__webryftAgent.probe({id})"),"contextId":context,"returnByValue":true}),|_,_|Ok(())).map_err(|e|e.to_string())
}
