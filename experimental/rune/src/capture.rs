//! Real-window capture: WebView2 pixels are decoded into Rune's backing canvas,
//! then Rune reads back its actual GPU frame. Headless placeholders do not qualify.
use crate::{preview::Mode, state::State};
use rune::Tx;
use std::path::PathBuf;

pub struct Capture {
    path: PathBuf,
    due: f64,
    stage: u8,
}
impl Capture {
    pub fn from_args() -> Option<Self> {
        let args: Vec<_> = std::env::args().collect();
        let due = args
            .windows(2)
            .find(|a| a[0] == "--capture-after")
            .and_then(|a| a[1].parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n >= 1.0 && *n <= 120.0)
            .unwrap_or(8.0);
        args.windows(2)
            .find(|a| a[0] == "--capture-workspace")
            .map(|a| Self {
                path: PathBuf::from(&a[1]),
                due,
                stage: 0,
            })
    }
    pub fn browser_arrived(&mut self) {
        if self.stage == 2 {
            self.stage = 3;
        }
    }
}
impl State {
    pub fn poll_capture(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut queued_frame = false;
        let overlay = self.context.is_some()
            || self.menu.is_some()
            || self.palette
            || self.settings
            || self.insertion.is_open()
            || self.closing.is_some();
        let Some(request) = &mut self.capture else {
            return false;
        };
        if request.stage == 0 {
            tx.wake_at(request.due);
            request.stage = 1;
        }
        if now < request.due || self.home {
            return false;
        }
        if request.stage == 1 {
            if self.preview.mode != Mode::Code && !self.preview.ready() {
                return false;
            }
            eprintln!(
                "Workspace capture requesting canvas at {:?}, mode {:?}: {}",
                self.preview.bounds, self.preview.mode, self.preview.message
            );
            // Native browser airspace is hidden while a Rune overlay is open.
            // Read back that overlay over the last browser pixels instead of
            // asking the deliberately hidden controller for a new capture.
            if self.preview.mode == Mode::Code || overlay {
                request.stage = 3;
            } else if let Some(host) = &self.preview.host {
                match host.capture() {
                    Ok(()) => request.stage = 2,
                    Err(e) => {
                        eprintln!("Workspace capture: {e}");
                        tx.close_window();
                        return false;
                    }
                }
            }
        }
        if request.stage == 3
            && (self.preview.mode == Mode::Code
                || self
                    .preview
                    .snapshot
                    .as_ref()
                    .is_some_and(|image| image.size().is_some()))
        {
            request.stage = 4;
            queued_frame = true;
            eprintln!("Workspace capture requesting Rune GPU frame");
            let path = request.path.clone();
            tx.capture_frame(move |s: &mut State, result, tx| {
                if let Some(request) = &mut s.capture {
                    request.stage = 5;
                }
                tx.cancel_wake(rune::WakeKey::new(0x5752594654434150));
                let result = result
                    .map_err(|e| e.to_string())
                    .and_then(|pixels| {
                        pixels
                            .to_png()
                            .ok_or_else(|| "Unable to encode GPU frame".into())
                    })
                    .and_then(|png| std::fs::write(&path, png).map_err(|e| e.to_string()));
                if let Err(e) = result {
                    eprintln!("Workspace capture: {e}");
                } else {
                    println!("Captured native workspace: {}", path.display());
                }
                tx.close_window();
            });
        }
        // Keep the native STA servicing the outstanding export. This timer is
        // disarmed by the GPU completion callback; ordinary idle editing never polls.
        if (2..=4).contains(&request.stage) {
            tx.wake_after_key(
                rune::WakeKey::new(0x5752594654434150),
                std::time::Duration::from_millis(16),
            );
        }
        queued_frame
    }
}
