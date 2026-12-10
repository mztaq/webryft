//! Optional Discord activity. UI frames publish only changed, privacy-filtered metadata.
//! One sleeping worker owns every connection, protocol operation and retry timer.
#[cfg(test)]
mod tests;
#[cfg(windows)]
mod transport;

use discord_rich_presence::activity::{Activity, Assets, Timestamps};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU8, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const APPLICATION_ID: &str = "1580164018029465662";
const ASSET: &str = "webryft";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub enabled: bool,
    pub share_filename: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: true,
            share_filename: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    mode: &'static str,
    language: &'static str,
    filename: Option<String>,
}
impl Snapshot {
    pub fn from_state(s: &crate::state::State) -> Option<Self> {
        if !s.session.discord.enabled || s.session.exam_mode {
            return None;
        }
        let document = s.docs.get(s.active).filter(|_| !s.home);
        Some(Self {
            mode: document.map_or("Home", |d| {
                if d.language() == "HTML" || s.preview_index().is_some() {
                    s.preview.mode.name()
                } else {
                    "Code"
                }
            }),
            language: document.map_or("", |d| d.language()),
            filename: document
                .filter(|_| s.session.discord.share_filename)
                .map(|d| {
                    // Even a caller-supplied document name cannot disclose a directory.
                    bounded(d.name.rsplit(['/', '\\']).next().unwrap_or(""), 96)
                }),
        })
    }
    fn activity(&self, started: i64) -> Activity<'static> {
        let details = if self.mode == "Home" {
            "Home".to_owned()
        } else {
            format!("{} view", self.mode)
        };
        let state = if self.mode == "Home" {
            "No file open".to_owned()
        } else if let Some(name) = &self.filename {
            bounded(&format!("{} · {name}", self.language), 128)
        } else {
            self.language.to_owned()
        };
        Activity::new()
            .name("Webryft")
            .details(details)
            .state(state)
            .assets(Assets::new().large_image(ASSET).large_text("Webryft"))
            .timestamps(Timestamps::new().start(started))
    }
}
fn bounded(value: &str, bytes: usize) -> String {
    let mut result = String::new();
    for c in value.chars().filter(|c| !c.is_control()) {
        if result.len() + c.len_utf8() > bytes {
            break;
        }
        result.push(c);
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    Waiting,
    Connected,
    Off,
    Unavailable,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Waiting => "Waiting for Discord",
            Self::Connected => "Connected",
            Self::Off => "Off",
            Self::Unavailable => "Unavailable",
        }
    }
}

#[derive(Default)]
struct Input {
    snapshot: Option<Snapshot>,
    stop: bool,
}
struct Shared {
    input: Mutex<Input>,
    wake: Condvar,
    status: AtomicU8,
    ui_wake: Option<rune::Waker>,
}
impl Shared {
    fn status(&self, status: Status) {
        if self.status.swap(status as u8, Ordering::Relaxed) != status as u8
            && let Some(wake) = &self.ui_wake
        {
            wake();
        }
    }
    fn latest(&self) -> (bool, Option<Snapshot>) {
        let input = self.input.lock().unwrap_or_else(|e| e.into_inner());
        (input.stop, input.snapshot.clone())
    }
}

pub struct Presence {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    started: i64,
}
impl Default for Presence {
    fn default() -> Self {
        Self {
            shared: Arc::new(Shared {
                input: Mutex::new(Input::default()),
                wake: Condvar::new(),
                status: AtomicU8::new(Status::Waiting as u8),
                ui_wake: None,
            }),
            thread: None,
            started: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .min(i64::MAX as u128) as i64,
        }
    }
}
impl Presence {
    pub fn start(&mut self, wake: rune::Waker) -> std::io::Result<()> {
        if self.thread.is_some() {
            return Ok(());
        }
        if let Some(shared) = Arc::get_mut(&mut self.shared) {
            shared.ui_wake = Some(wake);
        }
        #[cfg(windows)]
        {
            let shared = self.shared.clone();
            let started = self.started;
            self.thread = Some(
                std::thread::Builder::new()
                    .name("webryft-discord".into())
                    .spawn(move || {
                        run(
                            shared,
                            transport::Rpc::default(),
                            started,
                            Timing::default(),
                        );
                    })?,
            );
        }
        #[cfg(not(windows))]
        self.shared.status(Status::Unavailable);
        Ok(())
    }
    pub fn update(&self, snapshot: Option<Snapshot>) {
        let mut input = self.shared.input.lock().unwrap_or_else(|e| e.into_inner());
        if input.snapshot != snapshot && !input.stop {
            input.snapshot = snapshot;
            self.shared.wake.notify_one();
        }
    }
    pub fn status(&self) -> Status {
        match self.shared.status.load(Ordering::Relaxed) {
            1 => Status::Connected,
            2 => Status::Off,
            3 => Status::Unavailable,
            _ => Status::Waiting,
        }
    }
    pub fn shutdown(&mut self) {
        self.stop();
        // Only called at application quit, after the editing window is closing.
        // The worker performs the bounded clear/close, never the UI thread.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
    fn stop(&self) {
        self.shared
            .input
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stop = true;
        self.shared.wake.notify_one();
    }
}
impl Drop for Presence {
    fn drop(&mut self) {
        self.stop();
    }
}

trait Connection: Send + 'static {
    fn connect(&mut self) -> Result<(), String>;
    fn publish(&mut self, snapshot: &Snapshot, started: i64) -> Result<(), String>;
    fn heartbeat(&mut self) -> Result<(), String>;
    fn clear(&mut self);
    fn close(&mut self);
}
#[derive(Clone, Copy)]
struct Timing {
    retry: Duration,
    maximum_retry: Duration,
    heartbeat: Duration,
    update: Duration,
}
impl Default for Timing {
    fn default() -> Self {
        Self {
            retry: Duration::from_secs(1),
            maximum_retry: Duration::from_secs(30),
            heartbeat: Duration::from_secs(15),
            update: Duration::from_secs(5),
        }
    }
}
fn run(shared: Arc<Shared>, mut connection: impl Connection, started: i64, timing: Timing) {
    let mut connected = false;
    let mut published: Option<Snapshot> = None;
    let mut retry = timing.retry;
    let mut next_connect = Instant::now();
    let mut next_update = Instant::now();
    let mut next_heartbeat = Instant::now();
    loop {
        let (stop, desired) = shared.latest();
        if stop {
            break;
        }
        if desired.is_none() {
            if connected {
                connection.clear();
                connection.close();
                connected = false;
            }
            published = None;
            retry = timing.retry;
            next_connect = Instant::now();
            shared.status(Status::Off);
            let input = shared.input.lock().unwrap_or_else(|e| e.into_inner());
            let _guard = shared
                .wake
                .wait_while(input, |i| !i.stop && i.snapshot.is_none())
                .unwrap_or_else(|e| e.into_inner());
            continue;
        }
        // Removing filename permission clears the old activity immediately, bypassing
        // the normal update throttle, then reconnects with the redacted metadata.
        if connected
            && published.as_ref().is_some_and(|p| p.filename.is_some())
            && desired.as_ref().is_some_and(|d| d.filename.is_none())
        {
            connection.clear();
            connection.close();
            connected = false;
            published = None;
            next_connect = Instant::now();
        }
        let now = Instant::now();
        let result = if !connected && now >= next_connect {
            shared.status(Status::Waiting);
            connection.connect().map(|()| {
                connected = true;
                published = None;
                next_update = Instant::now();
                next_heartbeat = Instant::now() + timing.heartbeat;
            })
        } else if connected && desired != published && now >= next_update {
            // Re-read after a handshake/backoff. Never publish a queued pre-exam or
            // pre-privacy-change snapshot when the UI has already withdrawn it.
            let (stop, latest) = shared.latest();
            if stop {
                break;
            }
            if let Some(snapshot) = latest {
                connection.publish(&snapshot, started).map(|()| {
                    published = Some(snapshot);
                    shared.status(Status::Connected);
                    retry = timing.retry;
                    next_update = Instant::now() + timing.update;
                    next_heartbeat = Instant::now() + timing.heartbeat;
                })
            } else {
                continue;
            }
        } else if connected && now >= next_heartbeat {
            connection
                .heartbeat()
                .map(|()| next_heartbeat = Instant::now() + timing.heartbeat)
        } else {
            Ok(())
        };
        if result.is_err() {
            connection.close();
            connected = false;
            published = None;
            shared.status(Status::Waiting);
            next_connect = Instant::now() + retry;
            retry = (retry * 2).min(timing.maximum_retry);
        }
        let deadline = if connected {
            if shared.latest().1 != published {
                next_update.min(next_heartbeat)
            } else {
                next_heartbeat
            }
        } else {
            next_connect
        };
        let input = shared.input.lock().unwrap_or_else(|e| e.into_inner());
        // A metadata change that arrived during IPC must not be lost to a wait.
        if input.stop || input.snapshot != desired {
            continue;
        }
        let _guard = shared
            .wake
            .wait_timeout(input, deadline.saturating_duration_since(Instant::now()))
            .unwrap_or_else(|e| e.into_inner());
    }
    if connected {
        connection.clear();
    }
    connection.close();
    shared.status(Status::Off);
}

#[cfg(windows)]
pub fn smoke() -> Result<(), String> {
    transport::smoke()
}
