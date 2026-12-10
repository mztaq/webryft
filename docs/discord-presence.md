# Discord Rich Presence

Open **Preferences → Settings** (Ctrl+,). Discord Rich Presence is enabled by
default; **Share file name is disabled by default**. Settings are stored locally.
Exam mode disables Discord activity and connection attempts, including at startup.
It preserves the user's normal presence preferences for when exam mode ends.
`--exam` also enables this restriction before the presence worker starts.

Filename permission remains editable while presence is off or exam mode is active,
so it can be revoked before restoring presence. The exam-mode gate still prevents
all activity publication.

The activity uses application ID `1580164018029465662` and the uploaded `webryft`
asset. It shows Home or the current Code/Design/Split/Live mode, the active file's
language, and a session start timestamp. Discord renders elapsed time; Webryft
does not send per-second timer updates. Switching files/modes or reconnecting
does not reset the session clock. Home never exposes a previously active file.

With explicit filename permission, only a sanitized basename is sent, bounded to
96 UTF-8 bytes. Folder paths, project names, source text, recent history and
credentials are never included. Turning filename sharing off clears the old
activity immediately before reconnecting with redacted metadata. Turning presence
off or enabling exam mode clears the activity, closes IPC and suspends retries.
Discord's own activity visibility and privacy settings still apply.

## Native worker

One `webryft-discord` thread owns IPC. UI code supplies only changed metadata via
a coalescing mailbox; IPC never runs while holding that mailbox lock. The worker
sleeps on a condition variable, with no UI polling timer. Ordinary updates are
limited to one every five seconds. Connection retries back off from one second
to thirty seconds; connected sessions exchange a heartbeat every fifteen seconds
and recover from broken pipes without needing another UI action. Disabled/exam
sessions sleep until a policy change or shutdown.

The requested [discord-rich-presence library](https://docs.rs/discord-rich-presence/latest/discord_rich_presence/)
builds activities and activity/clear requests. Its `DiscordIpc` interface is
implemented over the safe `named_pipe` overlapped transport: the stock Windows
client has unbounded blocking reads and a flushing close. Webryft adds one-second
read/write deadlines, a 64 KiB frame limit, READY/error validation, response
draining and PING/PONG handling. It opens only Discord's ten standard local IPC
endpoints; this integration has no HTTP client or login/token storage.

Actual application quit signals and joins the worker after it clears/closes IPC;
all protocol work remains on the worker. Canceling a dirty-document close keeps
presence running. Dropping a connection also releases its pipe handle. Settings
and recovery retain their existing separate persistence paths.

## Verification

Automated tests use mocks and uniquely named local pipes, never a user's Discord
session. They verify wire payloads, asset ID, timestamp stability, filename/path
privacy, exam/off blocking, stale-handshake suppression, deduplication, reconnect,
shutdown, incoming pings, clear ACKs and stalled/oversized peer rejection. Rune
interaction tests exercise actual Settings switches and disabled controls. The
capture matrix includes dark/light and compact Settings dialogs.

Isolated, headless and screenshot sessions never start the presence worker.
For an explicit live check with Discord already running:

```powershell
experimental/rune/target/release/webryft.exe --discord-smoke
```

This publishes brief Code/HTML activity without a filename, validates the response
and heartbeat, then clears activity and closes IPC. It is not run by CI. The
native UI still uses Rune; no Discord SDK web shell or embedded browser is added.

![Native Windows Settings with Discord connected](images/rune-discord-settings-native.png)
![Light Settings capture](images/rune-discord-settings-light.png)
