use super::*;
use crate::{preview::Mode, state::State};
use std::sync::{atomic::AtomicBool, mpsc};

fn snapshot(mode: &'static str) -> Snapshot {
    Snapshot {
        mode,
        language: "HTML",
        filename: None,
    }
}
fn settings_source() -> State {
    let mut s = State::default();
    s.add(
        r"C:\private-project\secret-exam.html".into(),
        "<!-- confidential source -->".into(),
        None,
    );
    s
}

#[test]
fn activity_privacy_modes_logo_and_session_time_are_explicit() {
    let mut s = settings_source();
    let defaults: crate::session::Session = serde_json::from_str(r#"{"light":true}"#).unwrap();
    assert!(defaults.discord.enabled);
    assert!(!defaults.discord.share_filename);
    assert!(!defaults.exam_mode);
    for mode in Mode::ALL {
        s.preview.mode = mode;
        let activity = Snapshot::from_state(&s)
            .unwrap()
            .activity(1_800_000_000_123);
        let value = serde_json::to_value(activity).unwrap();
        assert_eq!(value["details"], format!("{} view", mode.name()));
        assert_eq!(value["state"], "HTML");
        assert_eq!(value["assets"]["large_image"], ASSET);
        assert_eq!(value["timestamps"]["start"], 1_800_000_000_123i64);
        let wire = value.to_string();
        for secret in ["private-project", "secret-exam", "confidential", "C:"] {
            assert!(!wire.contains(secret));
        }
    }
    s.session.discord.share_filename = true;
    let info = Snapshot::from_state(&s).unwrap();
    assert_eq!(info.filename.as_deref(), Some("secret-exam.html"));
    assert!(
        !serde_json::to_string(&info.activity(123))
            .unwrap()
            .contains("private-project")
    );
    s.home = true;
    let home = Snapshot::from_state(&s).unwrap();
    assert_eq!(home.mode, "Home");
    assert!(home.filename.is_none());
    s.session.exam_mode = true;
    assert!(Snapshot::from_state(&s).is_none());
    s.session.exam_mode = false;
    s.session.discord.enabled = false;
    assert!(Snapshot::from_state(&s).is_none());
    assert_eq!(bounded("é\n".repeat(100).as_str(), 9), "éééé");
}

#[derive(Debug)]
enum Call {
    Connect,
    Publish(Snapshot, i64),
    Ping,
    Clear,
    Close,
}
struct Mock {
    events: mpsc::Sender<(Call, std::thread::ThreadId)>,
    available: Arc<AtomicBool>,
    handshake: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
}
impl Mock {
    fn record(&self, call: Call) {
        let _ = self.events.send((call, std::thread::current().id()));
    }
}
impl Connection for Mock {
    fn connect(&mut self) -> Result<(), String> {
        self.record(Call::Connect);
        if let Some((began, release)) = self.handshake.take() {
            began.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(2)).unwrap();
        }
        if self.available.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Discord absent".into())
        }
    }
    fn publish(&mut self, snapshot: &Snapshot, started: i64) -> Result<(), String> {
        self.record(Call::Publish(snapshot.clone(), started));
        if self.available.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Discord restarted".into())
        }
    }
    fn heartbeat(&mut self) -> Result<(), String> {
        self.record(Call::Ping);
        if self.available.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err("Discord restarted".into())
        }
    }
    fn clear(&mut self) {
        self.record(Call::Clear);
    }
    fn close(&mut self) {
        self.record(Call::Close);
    }
}
fn timing() -> Timing {
    Timing {
        retry: Duration::from_millis(15),
        maximum_retry: Duration::from_millis(50),
        heartbeat: Duration::from_millis(50),
        update: Duration::from_millis(50),
    }
}
fn worker(
    initial: Option<Snapshot>,
    available: Arc<AtomicBool>,
    handshake: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
) -> (Presence, mpsc::Receiver<(Call, std::thread::ThreadId)>) {
    let mut presence = Presence::default();
    presence.update(initial);
    let shared = presence.shared.clone();
    let (send, events) = mpsc::channel();
    presence.thread = Some(std::thread::spawn(move || {
        run(
            shared,
            Mock {
                events: send,
                available,
                handshake,
            },
            456,
            timing(),
        )
    }));
    (presence, events)
}
fn until(
    events: &mpsc::Receiver<(Call, std::thread::ThreadId)>,
    condition: impl Fn(&Call) -> bool,
) -> Call {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let (call, thread) = events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("worker event timed out");
        assert_ne!(
            thread,
            std::thread::current().id(),
            "IPC ran on the UI/caller thread"
        );
        if condition(&call) {
            return call;
        }
    }
}

#[test]
fn worker_reconnects_without_ui_wakes_and_never_republishes_unchanged_activity() {
    let available = Arc::new(AtomicBool::new(false));
    let (mut presence, events) = worker(Some(snapshot("Code")), available.clone(), None);
    until(&events, |c| matches!(c, Call::Connect));
    available.store(true, Ordering::SeqCst);
    let Call::Publish(info, started) = until(&events, |c| matches!(c, Call::Publish(..))) else {
        unreachable!()
    };
    assert_eq!(info.mode, "Code");
    assert_eq!(started, 456);
    presence.update(Some(snapshot("Code")));
    until(&events, |c| {
        assert!(
            !matches!(c, Call::Publish(..)),
            "unchanged metadata was republished"
        );
        matches!(c, Call::Ping)
    });
    available.store(false, Ordering::SeqCst);
    until(&events, |c| matches!(c, Call::Close));
    available.store(true, Ordering::SeqCst);
    let Call::Publish(_, started) = until(&events, |c| matches!(c, Call::Publish(..))) else {
        unreachable!()
    };
    assert_eq!(started, 456, "reconnect reset the session clock");
    presence.shutdown();
    until(&events, |c| matches!(c, Call::Clear));
    until(&events, |c| matches!(c, Call::Close));
}

#[test]
fn off_and_exam_policy_sleep_without_connects_and_revoke_filename_immediately() {
    let (mut presence, events) = worker(None, Arc::new(AtomicBool::new(true)), None);
    assert!(
        events.recv_timeout(Duration::from_millis(100)).is_err(),
        "disabled worker attempted IPC"
    );
    let mut shared_name = snapshot("Design");
    shared_name.filename = Some("site.html".into());
    presence.update(Some(shared_name));
    until(&events, |c| matches!(c, Call::Publish(..)));
    presence.update(Some(snapshot("Design")));
    until(&events, |c| matches!(c, Call::Clear));
    let Call::Publish(info, _) = until(&events, |c| matches!(c, Call::Publish(..))) else {
        unreachable!()
    };
    assert!(info.filename.is_none());
    presence.update(None);
    until(&events, |c| matches!(c, Call::Clear));
    until(&events, |c| matches!(c, Call::Close));
    assert!(
        events.recv_timeout(Duration::from_millis(100)).is_err(),
        "exam/off worker kept polling"
    );
    presence.shutdown();
}

#[test]
fn withdrawing_permission_during_handshake_never_publishes_stale_metadata() {
    let (began_send, began) = mpsc::channel();
    let (release, release_recv) = mpsc::channel();
    let (mut presence, events) = worker(
        Some(snapshot("Split")),
        Arc::new(AtomicBool::new(true)),
        Some((began_send, release_recv)),
    );
    began.recv_timeout(Duration::from_secs(2)).unwrap();
    presence.update(None);
    release.send(()).unwrap();
    until(&events, |c| {
        assert!(!matches!(c, Call::Publish(..)));
        matches!(c, Call::Close)
    });
    presence.shutdown();
}
