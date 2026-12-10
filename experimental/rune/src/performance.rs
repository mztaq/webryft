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
        || std::env::var_os("WEBRYFT_PROFILE_IDLE_OUTPUT").is_some()
}
pub fn encoded(f: &FrameEncoded) {
    FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        if frames.len() < 4096 {
            frames.push(instrument(json!({"seq":f.seq(),"at_ms":ms(f.at()),"outcome":format!("{:?}", f.outcome()),"update_ms":f.update_ms(),"encode_ms":f.encode_ms(),"refresh_hz":f.refresh_hz()})));
        }
    });
}
pub fn finish_idle() {
    let Some(path) = std::env::var_os("WEBRYFT_PROFILE_IDLE_OUTPUT") else {
        return;
    };
    let result = FRAMES.with(|frames| {
        use std::io::Write;
        let file = std::fs::File::create(path)?;
        let mut output = std::io::BufWriter::new(file);
        serde_json::to_writer_pretty(&mut output, &*frames.borrow())
            .map_err(std::io::Error::other)?;
        output.flush()
    });
    if let Err(error) = result {
        eprintln!("Idle frame profiling: {error}");
    }
}
fn instrument(frame: Value) -> Value {
    #[cfg(feature = "instrumentation")]
    {
        let mut frame = frame;
        let phases = rune::take_frame_phases();
        frame["phases_wall_ms"] = json!(&phases[..6]);
        frame["phases_cpu_ms"] = json!(&phases[6..]);
        frame["phase_allocations_count_bytes"] = json!(rune::take_frame_allocations());
        frame["thread_cpu_ms"] = json!(rune::thread_cpu_ms());
        frame
    }
    #[cfg(not(feature = "instrumentation"))]
    {
        frame
    }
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
    observed_native_ms: Option<f64>,
    probe_sent: bool,
    child_ms: Option<f64>,
    readback_ms: f64,
    probe_error: Option<String>,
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
    child_probe: bool,
    first_drawn: std::cell::Cell<bool>,
    drawn_document: std::cell::Cell<Option<u64>>,
    launch_to_init_ms: Option<f64>,
    sample_limit: usize,
}
impl Performance {
    pub fn syntax_diagnostic(&self) -> bool {
        std::env::args().any(|a| a == "--profile-without-syntax")
    }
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
            child_probe: args.iter().any(|a| a == "--profile-child-presentation"),
            sample_limit: args
                .windows(2)
                .find(|pair| pair[0] == "--profile-samples")
                .and_then(|pair| pair[1].parse().ok())
                .filter(|n| (1..=1000).contains(n))
                .unwrap_or(40),
            first_drawn: std::cell::Cell::new(false),
            drawn_document: std::cell::Cell::new(None),
            launch_to_init_ms: std::env::var("WEBRYFT_PROFILE_START_EPOCH_MS")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .and_then(|start| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|now| now.as_secs_f64() * 1000.0 - start)
                })
                .filter(|elapsed| *elapsed >= 0.0 && *elapsed < 120000.0),
        })
    }
    pub fn drawn(&self, mode: Mode, ready: bool, document: Option<u64>) {
        self.first_drawn.set(true);
        self.drawn_document.set(document);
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
                "Profile state: home {}; documents {}; first drawn {}; status {}",
                self.home,
                self.docs.len(),
                perf.first_drawn.get(),
                self.status
            );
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
            if perf.cold_ms.is_none()
                && ready
                && (self.preview.host.is_some()
                    || self.preview_index().is_none()
                        && !self.home
                        && !self.docs.is_empty()
                        && perf.first_drawn.get()
                        && perf.drawn_document.get() == self.docs.get(self.active).map(|d| d.id))
            {
                perf.cold_ms = Some(perf.started.elapsed().as_secs_f64() * 1000.0);
                perf.next = now + 2.0;
            }
            if let Some(p) = perf.pending.borrow_mut().as_mut() {
                if ready
                    && (p.kind == "source_sync" || p.frame.is_some())
                    && p.observed_native_ms.is_none()
                {
                    p.observed_native_ms = Some(p.start.elapsed().as_secs_f64() * 1000.0);
                }
                if perf.child_probe
                    && p.mode != Mode::Code
                    && ready
                    && p.child_ms.is_none()
                    && p.probe_error.is_none()
                    && let Some(host) = &self.preview.host
                {
                    if !p.probe_sent {
                        match host.presentation_marker(perf.step as u32) {
                            Ok(()) => p.probe_sent = true,
                            Err(error) => p.probe_error = Some(error),
                        }
                    } else {
                        let began = Instant::now();
                        if host.presentation_observed(perf.step as u32) == Some(true) {
                            p.child_ms = Some(p.start.elapsed().as_secs_f64() * 1000.0);
                        }
                        p.readback_ms += began.elapsed().as_secs_f64() * 1000.0;
                        if p.start.elapsed() > Duration::from_secs(5) {
                            p.probe_error=Some("Child marker was not observed; check foregrounding, occlusion and display capture support".into());
                        }
                    }
                }
            }
            let complete = perf.pending.borrow().as_ref().is_some_and(|p| {
                ready
                    && (p.kind == "source_sync" || p.frame.is_some())
                    && (!perf.child_probe
                        || p.mode == Mode::Code
                        || p.child_ms.is_some()
                        || p.probe_error.is_some())
            });
            if complete {
                let p = perf
                    .pending
                    .borrow_mut()
                    .take()
                    .expect("pending measurement");
                perf.samples.push(json!({"mode":p.mode.name(),"kind":p.kind,"request_ms":ms(p.start),"dispatch_ms":p.dispatch_ms,"ready_ms":p.ready_frame_ms.or(p.observed_native_ms),"observed_ready_ms":p.observed_native_ms,"native_frame_ms":p.frame_ms,"frame_seq":p.frame,"revision":self.preview.revision(),"child_pixel_observed_ms":p.child_ms,"probe_readback_cpu_ms":p.readback_ms,"probe_error":p.probe_error}));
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
                if perf.step >= perf.sample_limit {
                    let result = json!({"schema":1,"cold_ready_from_state_init_ms":perf.cold_ms,"cold_ready_from_launcher_ms":perf.launch_to_init_ms.zip(perf.cold_ms).map(|(launch,ready)|launch+ready),"child_probe_enabled":perf.child_probe,"samples":perf.samples,"frames":FRAMES.with(|v|v.borrow().clone()),"renderer":self.preview.host.as_ref().map(|h|h.metrics()),"scope":"Native release window; readiness is loaded acknowledgement plus Rune drawn frame. Frame scanout is reported only when DXGI supplies it; excludes browser child scanout. First 4 mode samples warm caches; 2 ms polling is benchmark-only."});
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
                    let plain = self.preview_index().is_none();
                    let mode = if plain {
                        Mode::Code
                    } else if perf.step < 32 {
                        [Mode::Split, Mode::Live, Mode::Code, Mode::Design][perf.step % 4]
                    } else {
                        Mode::Design
                    };
                    let kind = if plain {
                        "typing"
                    } else if perf.step < 32 {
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
                        observed_native_ms: None,
                        probe_sent: false,
                        child_ms: None,
                        readback_ms: 0.0,
                        probe_error: None,
                    }));
                    if kind == "typing"
                        && let Some(doc) = self.docs.get_mut(self.active)
                    {
                        // Change visible glyphs, rather than waiting forever for
                        // a GPU frame after an invisible whitespace edit at EOF.
                        doc.edit.anchor = 0;
                        doc.edit.focus = 0;
                        doc.edit.insert(if perf.step.is_multiple_of(2) {
                            "/*x*/\n"
                        } else {
                            "/*y*/\n"
                        });
                        self.source_changed(tx);
                    }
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
