//! The requested library builds/sends Discord activities. This safe transport adds
//! deadlines, bounded frames, READY/error validation, ACK draining and PING/PONG.
use super::{APPLICATION_ID, Connection, Snapshot};
#[cfg(test)]
mod tests;
use discord_rich_presence::{DiscordIpc, error::Error};
use named_pipe::PipeClient;
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    time::{Duration, Instant},
};

const IO_TIMEOUT: Duration = Duration::from_secs(1);
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);
const MAX_FRAME: usize = 64 * 1024;

pub(super) struct Rpc {
    pipe: Option<PipeClient>,
    paths: Vec<String>,
}
impl Default for Rpc {
    fn default() -> Self {
        Self {
            pipe: None,
            paths: (0..10)
                .map(|i| format!(r"\\.\pipe\discord-ipc-{i}"))
                .collect(),
        }
    }
}
impl Rpc {
    fn reply(&mut self, expected: &str) -> Result<Value, String> {
        let end = Instant::now() + REPLY_TIMEOUT;
        while Instant::now() < end {
            let (opcode, frame) = self
                .recv()
                .map_err(|e| format!("Discord response ({expected}): {e:?}"))?;
            match opcode {
                2 => return Err("Discord closed the connection".into()),
                3 => self.send(frame, 4).map_err(|e| e.to_string())?,
                4 if expected == "PONG" => return Ok(frame),
                1 if frame["evt"] == "ERROR" => {
                    return Err("Discord rejected the activity or application ID".into());
                }
                1 if frame["evt"] == expected || frame["cmd"] == expected => return Ok(frame),
                _ => {}
            }
        }
        Err("Discord reply timed out".into())
    }
    fn set(&mut self, snapshot: &Snapshot, started: i64) -> Result<Value, String> {
        self.set_activity(snapshot.activity(started))
            .map_err(|e| e.to_string())?;
        self.reply("SET_ACTIVITY")
    }
}
impl DiscordIpc for Rpc {
    fn send(&mut self, data: Value, opcode: u8) -> Result<(), Error> {
        let body = data.to_string();
        if body.len() > MAX_FRAME {
            return Err(Error::WriteError(io::ErrorKind::InvalidInput.into()));
        }
        let mut packet = Vec::with_capacity(body.len() + 8);
        packet.extend_from_slice(&u32::from(opcode).to_le_bytes());
        packet.extend_from_slice(&(body.len() as u32).to_le_bytes());
        packet.extend_from_slice(body.as_bytes());
        DiscordIpc::write(self, &packet)
    }
    fn get_client_id(&self) -> &str {
        APPLICATION_ID
    }
    fn connect_ipc(&mut self) -> Result<(), Error> {
        self.pipe = None;
        for path in &self.paths {
            // A busy endpoint cannot stall discovery of the remaining endpoints.
            if let Ok(mut pipe) = PipeClient::connect_ms(path, 1) {
                pipe.set_read_timeout(Some(IO_TIMEOUT));
                pipe.set_write_timeout(Some(IO_TIMEOUT));
                self.pipe = Some(pipe);
                return Ok(());
            }
        }
        Err(Error::IPCConnectionFailed)
    }
    fn write(&mut self, mut data: &[u8]) -> Result<(), Error> {
        let pipe = self.pipe.as_mut().ok_or(Error::NotConnected)?;
        let end = Instant::now() + IO_TIMEOUT;
        while !data.is_empty() {
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::WriteError(io::ErrorKind::TimedOut.into()));
            }
            pipe.set_write_timeout(Some(remaining));
            let size = pipe.write(data).map_err(Error::WriteError)?;
            if size == 0 {
                return Err(Error::WriteError(io::ErrorKind::WriteZero.into()));
            }
            data = &data[size..];
        }
        Ok(())
    }
    fn read(&mut self, mut buffer: &mut [u8]) -> Result<(), Error> {
        let pipe = self.pipe.as_mut().ok_or(Error::NotConnected)?;
        let end = Instant::now() + IO_TIMEOUT;
        while !buffer.is_empty() {
            let remaining = end.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(Error::ReadError(io::ErrorKind::TimedOut.into()));
            }
            pipe.set_read_timeout(Some(remaining));
            let size = pipe.read(buffer).map_err(Error::ReadError)?;
            if size == 0 {
                return Err(Error::ReadError(io::ErrorKind::UnexpectedEof.into()));
            }
            buffer = &mut buffer[size..];
        }
        Ok(())
    }
    fn recv(&mut self) -> Result<(u32, Value), Error> {
        let mut header = [0u8; 8];
        DiscordIpc::read(self, &mut header)?;
        let opcode = u32::from_le_bytes(header[..4].try_into().map_err(|_| Error::DecodeOpcode)?);
        let length =
            u32::from_le_bytes(header[4..].try_into().map_err(|_| Error::DecodeHeader)?) as usize;
        if length > MAX_FRAME {
            return Err(Error::JsonParseResponse);
        }
        let mut bytes = vec![0; length];
        DiscordIpc::read(self, &mut bytes)?;
        let value = serde_json::from_slice(&bytes).map_err(|_| Error::JsonParseResponse)?;
        Ok((opcode, value))
    }
    fn close(&mut self) -> Result<(), Error> {
        // Dropping the pipe releases Discord activity even if an ACK fails. Do not
        // call FlushFileBuffers: it waits indefinitely for a hung peer to read.
        self.pipe = None;
        Ok(())
    }
}
impl Connection for Rpc {
    fn connect(&mut self) -> Result<(), String> {
        self.connect_ipc()
            .map_err(|e| format!("Open Discord IPC: {e:?}"))?;
        self.send(json!({"v":1,"client_id":APPLICATION_ID}), 0)
            .map_err(|e| e.to_string())?;
        self.reply("READY").map(|_| ())
    }
    fn publish(&mut self, snapshot: &Snapshot, started: i64) -> Result<(), String> {
        self.set(snapshot, started).map(|_| ())
    }
    fn heartbeat(&mut self) -> Result<(), String> {
        self.send(json!({"webryft":1}), 3)
            .map_err(|e| e.to_string())?;
        self.reply("PONG").map(|_| ())
    }
    fn clear(&mut self) {
        if self.clear_activity().is_ok() {
            let _ = self.reply("SET_ACTIVITY");
        }
    }
    fn close(&mut self) {
        let _ = DiscordIpc::close(self);
    }
}

pub(super) fn smoke() -> Result<(), String> {
    let mut rpc = Rpc::default();
    let result = (|| {
        Connection::connect(&mut rpc)?;
        let info = Snapshot {
            mode: "Code",
            language: "HTML",
            filename: None,
        };
        let started = super::Presence::default().started;
        let response = rpc.set(&info, started)?;
        if response["data"]["name"].as_str() != Some("Webryft")
            || response["data"]["details"] != "Code view"
            || response["data"]["state"] != "HTML"
            || response["data"]["assets"]["large_image"]
                .as_str()
                .is_none_or(str::is_empty)
            || response["data"]["timestamps"]["start"].as_i64().is_none()
        {
            return Err("Discord did not acknowledge Webryft activity".into());
        }
        rpc.heartbeat()?;
        // Brief, non-filename activity for an explicitly requested live smoke test.
        std::thread::sleep(Duration::from_secs(2));
        rpc.clear_activity().map_err(|e| e.to_string())?;
        rpc.reply("SET_ACTIVITY")?;
        println!(
            "Discord accepted Webryft activity, logo asset, Code/HTML metadata and session timestamp; heartbeat and clear acknowledged"
        );
        Ok(())
    })();
    Connection::close(&mut rpc);
    result
}
