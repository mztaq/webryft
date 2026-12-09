//! A weak, STA-local pool: controllers share an environment and its processes,
//! while closing the final surface releases the environment. No COM crosses threads.
use super::*;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    rc::Weak,
};
thread_local! { static POOL: RefCell<BTreeMap<PathBuf,Weak<RefCell<Environment>>>> = const { RefCell::new(BTreeMap::new()) }; }
pub(super) struct Environment {
    value: Option<ICoreWebView2Environment>,
    pending: Vec<(Weak<RefCell<Inner>>, HWND)>,
}
unsafe fn controller(
    owner: &Rc<RefCell<Inner>>,
    env: &ICoreWebView2Environment,
    parent: HWND,
) -> windows::core::Result<()> {
    let weak = Rc::downgrade(owner);
    let environment = env.clone();
    unsafe {
        env.CreateCoreWebView2Controller(
            parent,
            &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |result, controller| {
                    let Some(owner) = weak.upgrade() else {
                        if let Some(c) = controller {
                            let _ = c.Close();
                        }
                        return Ok(());
                    };
                    if owner.borrow().closed {
                        if let Some(c) = controller {
                            c.Close()?;
                        }
                        return Ok(());
                    }
                    if let Err(e) = result {
                        owner
                            .borrow()
                            .emit(Event::Error(format!("Create controller: {e}")));
                        return Ok(());
                    }
                    let Some(controller) = controller else {
                        return Err(E_FAIL.into());
                    };
                    match configure(&owner, &environment, &controller) {
                        Ok(()) => owner.borrow().emit(Event::Ready),
                        Err(e) => owner
                            .borrow()
                            .emit(Event::Error(format!("Configure controller: {e}"))),
                    }
                    Ok(())
                },
            )),
        )
    }
}
pub(super) unsafe fn attach(
    owner: &Rc<RefCell<Inner>>,
    parent: HWND,
    data: &Path,
) -> Result<Rc<RefCell<Environment>>, String> {
    let (lease, create) = POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        pool.retain(|_, v| v.strong_count() > 0);
        if let Some(existing) = pool.get(data).and_then(Weak::upgrade) {
            (existing, false)
        } else {
            let entry = Rc::new(RefCell::new(Environment {
                value: None,
                pending: vec![],
            }));
            pool.insert(data.to_owned(), Rc::downgrade(&entry));
            (entry, true)
        }
    });
    let existing = lease.borrow().value.clone();
    if let Some(env) = existing {
        unsafe {
            controller(owner, &env, parent).map_err(|e| e.to_string())?;
        }
    } else {
        lease
            .borrow_mut()
            .pending
            .push((Rc::downgrade(owner), parent));
    }
    if create {
        let shared = lease.clone();
        let callback = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |result, environment| {
                let pending = std::mem::take(&mut shared.borrow_mut().pending);
                if let Err(e) = result {
                    for (owner, _) in pending {
                        if let Some(owner) = owner.upgrade() {
                            owner
                                .borrow()
                                .emit(Event::Error(format!("Create environment: {e}")));
                        }
                    }
                    return Ok(());
                }
                let Some(env) = environment else {
                    return Err(E_FAIL.into());
                };
                shared.borrow_mut().value = Some(env.clone());
                for (owner, parent) in pending {
                    if let Some(owner) = owner.upgrade()
                        && !owner.borrow().closed
                    {
                        unsafe {
                            controller(&owner, &env, parent)?;
                        }
                    }
                }
                Ok(())
            },
        ));
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &HSTRING::from(data.as_os_str()),
                None,
                &callback,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(lease)
}
