use super::*;
use named_pipe::{PipeOptions, PipeServer};
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(0);

fn pipe() -> (String, named_pipe::ConnectingServer) {
    let name = format!(
        r"\\.\pipe\webryft-discord-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let server = PipeOptions::new(&name).single().unwrap();
    (name, server)
}
fn read(server: &mut PipeServer) -> (u32, Value) {
    let mut header = [0; 8];
    server.read_exact(&mut header).unwrap();
    let opcode = u32::from_le_bytes(header[..4].try_into().unwrap());
    let length = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    assert!(length < MAX_FRAME);
    let mut bytes = vec![0; length];
    server.read_exact(&mut bytes).unwrap();
    (opcode, serde_json::from_slice(&bytes).unwrap())
}
fn send(server: &mut PipeServer, opcode: u32, value: Value) {
    let bytes = serde_json::to_vec(&value).unwrap();
    server.write_all(&opcode.to_le_bytes()).unwrap();
    server
        .write_all(&(bytes.len() as u32).to_le_bytes())
        .unwrap();
    server.write_all(&bytes).unwrap();
}

#[test]
fn actual_named_pipe_validates_handshake_assets_ack_ping_and_clear() {
    let (name, server) = pipe();
    let peer = std::thread::spawn(move || {
        let mut server = server.wait_ms(3000).unwrap().unwrap();
        server.set_read_timeout(Some(Duration::from_secs(2)));
        server.set_write_timeout(Some(Duration::from_secs(2)));
        let (op, hello) = read(&mut server);
        assert_eq!(op, 0);
        assert_eq!(hello["client_id"], APPLICATION_ID);
        send(&mut server, 1, json!({"cmd":"DISPATCH","evt":"READY"}));
        let (op, activity) = read(&mut server);
        assert_eq!(op, 1);
        assert_eq!(activity["cmd"], "SET_ACTIVITY");
        let info = &activity["args"]["activity"];
        assert_eq!(info["assets"]["large_image"], "webryft");
        assert_eq!(info["state"], "HTML");
        assert_eq!(info["details"], "Split view");
        assert_eq!(info["timestamps"]["start"], 123);
        // Handle a Discord-originated ping while waiting for the activity ACK.
        send(&mut server, 3, json!({"ping":1}));
        assert_eq!(read(&mut server).0, 4);
        send(&mut server, 1, json!({"cmd":"SET_ACTIVITY","data":info}));
        let (op, ping) = read(&mut server);
        assert_eq!(op, 3);
        send(&mut server, 4, ping);
        let (_, clear) = read(&mut server);
        assert!(clear["args"]["activity"].is_null());
        send(&mut server, 1, json!({"cmd":"SET_ACTIVITY","data":null}));
    });
    let mut rpc = Rpc {
        pipe: None,
        paths: vec![name],
    };
    Connection::connect(&mut rpc).unwrap();
    rpc.publish(
        &Snapshot {
            mode: "Split",
            language: "HTML",
            filename: None,
        },
        123,
    )
    .unwrap();
    rpc.heartbeat().unwrap();
    rpc.clear();
    Connection::close(&mut rpc);
    peer.join().unwrap();
}

#[test]
fn silent_or_oversized_peers_are_bounded_and_rejected() {
    for oversized in [false, true] {
        let (name, server) = pipe();
        let (release, wait) = std::sync::mpsc::channel();
        let peer = std::thread::spawn(move || {
            let mut server = server.wait_ms(3000).unwrap().unwrap();
            server.set_read_timeout(Some(Duration::from_secs(2)));
            read(&mut server);
            if oversized {
                server.write_all(&1u32.to_le_bytes()).unwrap();
                server
                    .write_all(&((MAX_FRAME + 1) as u32).to_le_bytes())
                    .unwrap();
            }
            let _ = wait.recv_timeout(Duration::from_secs(3));
        });
        let mut rpc = Rpc {
            pipe: None,
            paths: vec![name],
        };
        let before = Instant::now();
        assert!(Connection::connect(&mut rpc).is_err());
        assert!(
            before.elapsed() < Duration::from_secs(2),
            "IPC deadline was not enforced"
        );
        Connection::close(&mut rpc);
        release.send(()).unwrap();
        peer.join().unwrap();
    }
}

#[test]
fn worker_recovers_from_an_actual_pipe_server_restart_and_clears_on_quit() {
    use super::super::{Presence, Timing, run};
    let (name, first_server) = pipe();
    let server_name = name.clone();
    let (observed_send, observed) = std::sync::mpsc::channel();
    let peer = std::thread::spawn(move || {
        let mut first = Some(first_server);
        for generation in 0..2 {
            let connector = first
                .take()
                .unwrap_or_else(|| PipeOptions::new(&server_name).single().unwrap());
            let mut server = connector.wait_ms(3000).unwrap().unwrap();
            server.set_read_timeout(Some(Duration::from_secs(2)));
            server.set_write_timeout(Some(Duration::from_secs(2)));
            assert_eq!(read(&mut server).0, 0);
            send(&mut server, 1, json!({"evt":"READY"}));
            let (_, frame) = read(&mut server);
            assert_eq!(frame["args"]["activity"]["timestamps"]["start"], 789);
            assert_eq!(frame["args"]["activity"]["state"], "HTML");
            send(&mut server, 1, json!({"cmd":"SET_ACTIVITY"}));
            observed_send.send(generation).unwrap();
            if generation == 0 {
                // Disconnect without replying to the heartbeat, as a process restart does.
                assert_eq!(read(&mut server).0, 3);
            } else {
                loop {
                    let (opcode, frame) = read(&mut server);
                    if opcode == 3 {
                        send(&mut server, 4, frame);
                    } else {
                        assert!(frame["args"]["activity"].is_null());
                        send(&mut server, 1, json!({"cmd":"SET_ACTIVITY"}));
                        break;
                    }
                }
            }
        }
    });
    let mut presence = Presence::default();
    presence.update(Some(Snapshot {
        mode: "Split",
        language: "HTML",
        filename: None,
    }));
    let shared = presence.shared.clone();
    presence.thread = Some(std::thread::spawn(move || {
        run(
            shared,
            Rpc {
                pipe: None,
                paths: vec![name],
            },
            789,
            Timing {
                retry: Duration::from_millis(15),
                maximum_retry: Duration::from_millis(50),
                heartbeat: Duration::from_millis(30),
                update: Duration::from_millis(30),
            },
        )
    }));
    assert_eq!(observed.recv_timeout(Duration::from_secs(3)).unwrap(), 0);
    assert_eq!(observed.recv_timeout(Duration::from_secs(3)).unwrap(), 1);
    presence.shutdown();
    peer.join().unwrap();
}
