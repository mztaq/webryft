//! Opt-in, isolated real-window measurements. No telemetry or timers in normal use.
use crate::{preview::Mode, state::State};
use rune::{FrameEncoded, FramePresented, Tx};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    path::PathBuf,
    time::{Duration, Instant},
};

thread_local! {
    static ORIGIN: Instant = Instant::now();
    static FRAMES: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}
fn ms(at: Instant) -> f64 {
    ORIGIN.with(|o| at.saturating_duration_since(*o).as_secs_f64() * 1000.0)
}
pub fn enabled() -> bool {
    std::env::args().any(|a| a == "--profile-views")
}
pub fn encoded(f: &FrameEncoded) {
    FRAMES.with(|frames| frames.borrow_mut().push(json!({"seq":f.seq(),"at_ms":ms(f.at()),"outcome":format!("{:?}", f.outcome()),"update_ms":f.update_ms(),"encode_ms":f.encode_ms(),"refresh_hz":f.refresh_hz()})));
}
pub fn presented(f: &FramePresented) {
    FRAMES.with(|frames| {
        if let Some(frame) = frames
            .borrow_mut()
            .iter_mut()
            .rev()
            .find(|v| v["seq"] == f.seq())
        {
            frame["scanout_ms"] = f.presented_at().map(ms).into();
        }
    });
}
struct Pending {
    start: Instant,
    mode: Mode,
    kind: &'static str,
    frame: Option<u64>,
    frame_ms: Option<f64>,
    ready_frame_ms: Option<f64>,
    dispatch_ms: f64,
}
pub struct Performance {
    path: PathBuf,
    started: Instant,
    cold_ms: Option<f64>,
    next: f64,
    step: usize,
    pending: RefCell<Option<Pending>>,
    samples: Vec<Value>,
    done: bool,
}
impl Performance {
    pub fn from_args() -> Option<Self> {
        let args: Vec<_> = std::env::args().collect();
        let path = args
            .windows(2)
            .find(|a| a[0] == "--profile-views")?
            .get(1)?
            .into();
        ORIGIN.with(|_| ());
        Some(Self {
            path,
            started: Instant::now(),
            cold_ms: None,
            next: 0.0,
            step: 0,
            pending: RefCell::new(None),
            samples: vec![],
            done: false,
        })
    }
    pub fn drawn(&self, mode: Mode, ready: bool) {
        if let Some(p) = self.pending.borrow_mut().as_mut()
            && p.mode == mode
            && p.frame.is_none()
        {
            p.frame = FRAMES.with(|f| f.borrow().last().and_then(|v| v["seq"].as_u64()));
            p.frame_ms = Some(p.start.elapsed().as_secs_f64() * 1000.0);
            if ready {
                p.ready_frame_ms = p.frame_ms;
            }
        }
    }
}
impl State {
    pub fn poll_performance(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(mut perf) = self.performance.take() else {
            return false;
        };
        let changed = if perf.done {
            false
        } else if perf.started.elapsed() > Duration::from_secs(120) {
            eprintln!(
                "View benchmark timed out: {}; step {}; mode {:?}; ready {}; revision {}; pending {:?}; renderer {}",
                self.preview.message,
                perf.step,
                self.preview.mode,
                self.preview.ready(),
                self.preview.revision(),
                perf.pending
                    .borrow()
                    .as_ref()
                    .map(|p| (p.mode, p.kind, p.frame, p.frame_ms)),
                self.preview
                    .host
                    .as_ref()
                    .map(|h| h.metrics())
                    .unwrap_or(Value::Null)
            );
            tx.close_window();
            perf.done = true;
            false
        } else {
            tx.wake_after_key(
                rune::WakeKey::new(0x5752594654504552),
                Duration::from_millis(2),
            );
            let ready = self.preview.mode == Mode::Code
                || (self.preview.ready()
                    && self.preview_index().is_some_and(|i| {
                        self.preview
                            .model
                            .as_ref()
                            .is_some_and(|m| m.source == self.docs[i].edit.text)
                    }));
            if perf.cold_ms.is_none() && ready && self.preview.host.is_some() {
                perf.cold_ms = Some(perf.started.elapsed().as_secs_f64() * 1000.0);
                perf.next = now + 2.0;
            }
            let complete = perf
                .pending
                .borrow()
                .as_ref()
                .is_some_and(|p| ready && (p.kind == "source_sync" || p.frame.is_some()));
            if complete {
                let p = perf
                    .pending
                    .borrow_mut()
                    .take()
                    .expect("pending measurement");
                perf.samples.push(json!({"mode":p.mode.name(),"kind":p.kind,"request_ms":ms(p.start),"dispatch_ms":p.dispatch_ms,"ready_ms":p.ready_frame_ms.unwrap_or_else(||p.start.elapsed().as_secs_f64()*1000.0),"observed_ready_ms":p.start.elapsed().as_secs_f64()*1000.0,"native_frame_ms":p.frame_ms,"frame_seq":p.frame,"revision":self.preview.revision()}));
                eprintln!(
                    "View sample {}: {:?} {} {:.3}ms",
                    perf.step,
                    p.mode,
                    p.kind,
                    p.start.elapsed().as_secs_f64() * 1000.0
                );
                perf.next = now + 0.2;
            }
            if perf.cold_ms.is_some() && perf.pending.borrow().is_none() && now >= perf.next {
                if perf.step >= 40 {
                    let result = json!({"schema":1,"cold_ready_from_state_init_ms":perf.cold_ms,"samples":perf.samples,"frames":FRAMES.with(|v|v.borrow().clone()),"renderer":self.preview.host.as_ref().map(|h|h.metrics()),"scope":"Native release window; readiness is loaded acknowledgement plus Rune drawn frame. Frame scanout is reported only when DXGI supplies it; excludes browser child scanout. First 4 mode samples warm caches; 2 ms polling is benchmark-only."});
                    if let Err(e) = std::fs::write(
                        &perf.path,
                        serde_json::to_vec_pretty(&result).expect("benchmark JSON"),
                    ) {
                        eprintln!("View benchmark: {e}");
                    } else {
                        println!("View benchmark complete: {}", perf.path.display());
                    }
                    tx.cancel_wake(rune::WakeKey::new(0x5752594654504552));
                    tx.close_window();
                    perf.done = true;
                } else {
                    let mode = if perf.step < 32 {
                        [Mode::Split, Mode::Live, Mode::Code, Mode::Design][perf.step % 4]
                    } else {
                        Mode::Design
                    };
                    let kind = if perf.step < 32 {
                        "switch"
                    } else {
                        "source_sync"
                    };
                    perf.pending.replace(Some(Pending {
                        start: Instant::now(),
                        mode,
                        kind,
                        frame: None,
                        frame_ms: None,
                        ready_frame_ms: None,
                        dispatch_ms: 0.0,
                    }));
                    if kind == "source_sync"
                        && let Some(doc) = self.docs.get_mut(self.active)
                    {
                        let point = doc.edit.text.find("</body>").unwrap_or(doc.edit.text.len());
                        doc.edit.anchor = point;
                        doc.edit.focus = point;
                        doc.edit.insert(&format!("<!--benchmark {}-->", perf.step));
                        self.source_changed(tx);
                    }
                    let dispatch = Instant::now();
                    self.set_mode(mode, tx);
                    if let Some(pending) = perf.pending.borrow_mut().as_mut() {
                        pending.dispatch_ms = dispatch.elapsed().as_secs_f64() * 1000.0;
                    }
                    perf.step += 1;
                }
                true
            } else {
                complete
            }
        };
        self.performance = Some(perf);
        changed
    }
}
