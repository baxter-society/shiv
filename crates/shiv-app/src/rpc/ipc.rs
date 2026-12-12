//! Minimal native Discord IPC client over Unix domain sockets and Windows named pipes.

use std::io::{self, Read, Write};
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::time::Duration;

use serde::Serialize;

/// Default Discord Application ID (shared with `deadlock-rpc` for Deadlock branding & assets).
pub const DEFAULT_DISCORD_APP_ID: &str = "1566683259763429509";

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

const MAX_IPC_FRAME_BYTES: usize = 64 * 1024;
const IPC_SLOT_COUNT: u8 = 10;
#[cfg(unix)]
/// Generous because Vesktop 1.7+ validates the client ID against Discord's API before
/// replying `READY`; only the RPC worker blocks on it.
const IPC_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Structured Discord Rich Presence activity payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamps: Option<ActivityTimestamps>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assets: Option<ActivityAssets>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub party: Option<ActivityParty>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<ActivityButton>,
}

/// Session start timestamp (Unix seconds).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityTimestamps {
    pub start: i64,
}

/// Large and small image asset keys/URLs and tooltips.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityAssets {
    pub large_image: String,
    pub large_text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub small_text: Option<String>,
}

/// Party size indicator (`[current, max]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityParty {
    pub size: [u8; 2],
}

/// External link button shown on the Discord profile card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActivityButton {
    pub label: String,
    pub url: String,
}

#[derive(Serialize)]
struct HandshakePayload<'a> {
    v: u8,
    client_id: &'a str,
}

#[derive(Serialize)]
struct SetActivityCommand<'a> {
    cmd: &'static str,
    args: SetActivityArgs<'a>,
    nonce: String,
}

#[derive(Serialize)]
struct SetActivityArgs<'a> {
    pid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    activity: Option<&'a ActivityPayload>,
}

/// Blocking Discord IPC client parameterized by transport for deterministic tests.
pub struct DiscordIpc<S> {
    stream: S,
    nonce: u64,
    pid: u32,
}

#[cfg(unix)]
pub type PlatformStream = std::os::unix::net::UnixStream;

#[cfg(windows)]
pub type PlatformStream = std::fs::File;

impl DiscordIpc<PlatformStream> {
    /// Worker body: connect to the local Discord IPC socket/pipe and complete the v1 handshake.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when Discord is not running or rejects the handshake.
    pub fn connect(app_id: &str) -> io::Result<Self> {
        let stream = open_platform_stream()?;
        Self::handshake(stream, app_id)
    }
}

impl<S: Read + Write> DiscordIpc<S> {
    /// Worker body: complete the Discord IPC v1 handshake over an already-opened stream.
    ///
    /// # Errors
    ///
    /// Returns an I/O error on transport failure, protocol error, or peer close.
    pub fn handshake(stream: S, app_id: &str) -> io::Result<Self> {
        let mut client = Self {
            stream,
            nonce: 0,
            pid: std::process::id(),
        };
        let payload = serde_json::to_vec(&HandshakePayload {
            v: 1,
            client_id: app_id,
        })
        .map_err(io::Error::other)?;
        client.write_frame(OP_HANDSHAKE, &payload)?;
        let (op, body) = client.read_frame_handling_pings()?;
        if op == OP_CLOSE {
            return Err(io::Error::new(
                io::ErrorKind::ConnectionRefused,
                "Discord closed the IPC handshake",
            ));
        }
        if op != OP_FRAME || body.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unexpected Discord handshake opcode {op}"),
            ));
        }
        Ok(client)
    }

    /// Worker body: publish `activity` to Discord.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the socket breaks or Discord closes the connection.
    pub fn set_activity(&mut self, activity: &ActivityPayload) -> io::Result<()> {
        self.send_activity(Some(activity))
    }

    /// Worker body: clear any active Rich Presence card for this process.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if the socket breaks or Discord closes the connection.
    pub fn clear_activity(&mut self) -> io::Result<()> {
        self.send_activity(None)
    }

    /// Worker body: send a polite `OP_CLOSE` frame before dropping the socket.
    pub fn close(mut self) {
        let _ = self.write_frame(OP_CLOSE, b"{}");
    }

    /// Worker body: send a `SET_ACTIVITY` command and read the acknowledgment frame.
    fn send_activity(&mut self, activity: Option<&ActivityPayload>) -> io::Result<()> {
        self.nonce = self.nonce.wrapping_add(1);
        let cmd = SetActivityCommand {
            cmd: "SET_ACTIVITY",
            args: SetActivityArgs {
                pid: self.pid,
                activity,
            },
            nonce: format!("shiv-{}", self.nonce),
        };
        let payload = serde_json::to_vec(&cmd).map_err(io::Error::other)?;
        self.write_frame(OP_FRAME, &payload)?;
        let (op, _) = self.read_frame_handling_pings()?;
        if op == OP_CLOSE {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "Discord closed the IPC connection",
            ));
        }
        Ok(())
    }

    /// Worker body: write a framed Discord IPC message as one contiguous write.
    fn write_frame(&mut self, opcode: u32, payload: &[u8]) -> io::Result<()> {
        let len = u32::try_from(payload.len()).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidInput, "Discord IPC payload too large")
        })?;
        // One write keeps header and body in a single chunk, like the upstream
        // `discord-rich-presence` crate, for IPC servers that parse per readable event.
        let mut frame = Vec::with_capacity(8 + payload.len());
        frame.extend_from_slice(&opcode.to_le_bytes());
        frame.extend_from_slice(&len.to_le_bytes());
        frame.extend_from_slice(payload);
        self.stream.write_all(&frame)?;
        self.stream.flush()
    }

    /// Worker body: read the next non-PING frame, replying with PONG to any PINGs.
    fn read_frame_handling_pings(&mut self) -> io::Result<(u32, Vec<u8>)> {
        for _ in 0..4 {
            let (op, body) = self.read_frame()?;
            if op == OP_PING {
                self.write_frame(OP_PONG, &body)?;
                continue;
            }
            return Ok((op, body));
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "too many consecutive Discord IPC PING frames",
        ))
    }

    /// Worker body: read one length-bounded Discord IPC frame.
    fn read_frame(&mut self) -> io::Result<(u32, Vec<u8>)> {
        let mut header = [0u8; 8];
        self.stream.read_exact(&mut header)?;
        let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if len > MAX_IPC_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Discord IPC frame exceeded {MAX_IPC_FRAME_BYTES} bytes ({len})"),
            ));
        }
        let mut body = vec![0u8; len];
        self.stream.read_exact(&mut body)?;
        Ok((opcode, body))
    }
}

/// Sandboxed Discord clients that expose `discord-ipc-N` under a per-app runtime directory.
#[cfg(unix)]
const FLATPAK_APP_IDS: &[&str] = &[
    "com.discordapp.Discord",
    "com.discordapp.DiscordCanary",
    "com.discordapp.DiscordPTB",
    "dev.vencord.Vesktop",
    "io.github.equicord.equibop",
    "app.legcord.Legcord",
];
#[cfg(unix)]
const SNAP_NAMES: &[&str] = &["discord", "discord-canary", "vesktop"];

#[cfg(unix)]
/// Worker body: probe native, Flatpak, and Snap Discord IPC Unix sockets in priority order.
fn open_platform_stream() -> io::Result<PlatformStream> {
    let dirs = unix_socket_dirs(
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
        current_uid(),
        ["TMPDIR", "TMP", "TEMP"]
            .iter()
            .filter_map(|var| std::env::var_os(var).map(PathBuf::from)),
    );
    let mut last_err = None;
    let mut searched = Vec::new();
    for dir in &dirs {
        if !dir.is_dir() {
            continue;
        }
        searched.push(dir.as_path());
        for slot in 0..IPC_SLOT_COUNT {
            let path = dir.join(format!("discord-ipc-{slot}"));
            match std::os::unix::net::UnixStream::connect(&path) {
                Ok(stream) => {
                    let _ = stream.set_read_timeout(Some(IPC_IO_TIMEOUT));
                    let _ = stream.set_write_timeout(Some(IPC_IO_TIMEOUT));
                    return Ok(stream);
                }
                // A missing socket says nothing; a stale or refused one is the useful diagnosis.
                Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                Err(err) => {
                    last_err = Some(io::Error::new(
                        err.kind(),
                        format!("{}: {err}", path.display()),
                    ));
                }
            }
        }
    }
    Err(last_err.unwrap_or_else(|| socket_not_found(&searched)))
}

#[cfg(unix)]
#[cold]
#[inline(never)]
fn socket_not_found(dirs: &[&std::path::Path]) -> io::Error {
    let searched = dirs
        .iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join(", ");
    io::Error::new(
        io::ErrorKind::NotFound,
        format!("no discord-ipc-* socket in {searched}"),
    )
}

/// Real user ID of this process, read from `/proc/self` ownership without libc.
#[cfg(unix)]
fn current_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Ordered, de-duplicated directories that may hold `discord-ipc-N` sockets.
///
/// Falls back to `/run/user/<uid>` when `XDG_RUNTIME_DIR` is unset (e.g. Steam launch
/// wrappers or desktop launchers that scrub the environment).
#[cfg(unix)]
fn unix_socket_dirs(
    xdg_runtime: Option<PathBuf>,
    uid: Option<u32>,
    tmp_vars: impl IntoIterator<Item = PathBuf>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push_unique = |path: PathBuf| {
        if !path.as_os_str().is_empty() && !dirs.contains(&path) {
            dirs.push(path);
        }
    };
    let runtimes = xdg_runtime
        .into_iter()
        .chain(uid.map(|uid| PathBuf::from(format!("/run/user/{uid}"))));
    for base in runtimes {
        push_unique(base.clone());
        for app in FLATPAK_APP_IDS {
            push_unique(base.join("app").join(app));
            push_unique(base.join(".flatpak").join(app).join("xdg-run"));
        }
        for snap in SNAP_NAMES {
            push_unique(base.join(format!("snap.{snap}")));
        }
    }
    for tmp in tmp_vars {
        push_unique(tmp);
    }
    push_unique(PathBuf::from("/tmp"));
    dirs
}

#[cfg(windows)]
/// Worker body: probe Windows named pipes `\\.\pipe\discord-ipc-0..9`.
fn open_platform_stream() -> io::Result<PlatformStream> {
    let mut last_err = io::Error::new(io::ErrorKind::NotFound, "Discord IPC pipe not found");
    for slot in 0..IPC_SLOT_COUNT {
        let path = format!(r"\\.\pipe\discord-ipc-{slot}");
        match std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        {
            Ok(pipe) => return Ok(pipe),
            Err(err) => last_err = err,
        }
    }
    Err(last_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct MockPipe {
        incoming: VecDeque<u8>,
        outgoing: Vec<u8>,
        write_calls: usize,
    }

    impl MockPipe {
        fn new() -> Self {
            Self {
                incoming: VecDeque::new(),
                outgoing: Vec::new(),
                write_calls: 0,
            }
        }

        fn push_frame(&mut self, op: u32, body: &[u8]) {
            self.incoming.extend(op.to_le_bytes());
            self.incoming.extend((body.len() as u32).to_le_bytes());
            self.incoming.extend(body);
        }

        fn decode_outgoing(&self) -> Vec<(u32, serde_json::Value)> {
            let mut frames = Vec::new();
            let mut cursor = &self.outgoing[..];
            while cursor.len() >= 8 {
                let op = u32::from_le_bytes([cursor[0], cursor[1], cursor[2], cursor[3]]);
                let len = u32::from_le_bytes([cursor[4], cursor[5], cursor[6], cursor[7]]) as usize;
                let body = &cursor[8..8 + len];
                let json = serde_json::from_slice(body).unwrap();
                frames.push((op, json));
                cursor = &cursor[8 + len..];
            }
            assert!(cursor.is_empty());
            frames
        }
    }

    impl Read for MockPipe {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = buf.len().min(self.incoming.len());
            for slot in &mut buf[..n] {
                *slot = self.incoming.pop_front().unwrap();
            }
            Ok(n)
        }
    }

    impl Write for MockPipe {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.write_calls += 1;
            self.outgoing.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn handshake_set_clear_and_ping_round_trip() {
        let mut pipe = MockPipe::new();
        pipe.push_frame(OP_FRAME, br#"{"evt":"READY"}"#);
        pipe.push_frame(OP_PING, br#"{"ping":1}"#);
        pipe.push_frame(OP_FRAME, br#"{"cmd":"SET_ACTIVITY"}"#);
        pipe.push_frame(OP_FRAME, br#"{"cmd":"SET_ACTIVITY"}"#);

        let mut client = DiscordIpc::handshake(pipe, DEFAULT_DISCORD_APP_ID).unwrap();
        let activity = ActivityPayload {
            details: Some("Playing as Shiv".into()),
            state: Some("Standard Match".into()),
            timestamps: Some(ActivityTimestamps {
                start: 1_700_000_000,
            }),
            assets: Some(ActivityAssets {
                large_image: "https://assets.deadlock-api.com/shiv.png".into(),
                large_text: "Shiv".into(),
                small_image: Some("deadlock_logo".into()),
                small_text: Some("Deadlock".into()),
            }),
            party: None,
            buttons: vec![ActivityButton {
                label: "View on Deadchaps".into(),
                url: "https://www.deadchaps.gg/player/64826869".into(),
            }],
        };
        client.set_activity(&activity).unwrap();
        client.clear_activity().unwrap();

        let frames = client.stream.decode_outgoing();
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].0, OP_HANDSHAKE);
        assert_eq!(frames[0].1["client_id"], DEFAULT_DISCORD_APP_ID);
        assert_eq!(frames[1].0, OP_FRAME);
        assert_eq!(frames[1].1["cmd"], "SET_ACTIVITY");
        assert_eq!(
            frames[1].1["args"]["activity"]["details"],
            "Playing as Shiv"
        );
        assert_eq!(
            frames[1].1["args"]["activity"]["buttons"][0]["label"],
            "View on Deadchaps"
        );
        assert_eq!(frames[2].0, OP_PONG);
        assert_eq!(frames[3].0, OP_FRAME);
        assert!(frames[3].1["args"].get("activity").is_none());
        // arRPC regression: each frame (header + body) must leave in exactly one write.
        assert_eq!(client.stream.write_calls, frames.len());
    }

    #[cfg(unix)]
    #[test]
    fn socket_dirs_fall_back_to_run_user_and_cover_sandboxed_clients() {
        let dirs = unix_socket_dirs(None, Some(1000), [PathBuf::from("/tmp")]);
        assert_eq!(dirs[0], PathBuf::from("/run/user/1000"));
        assert!(dirs.contains(&PathBuf::from("/run/user/1000/app/dev.vencord.Vesktop")));
        assert!(dirs.contains(&PathBuf::from(
            "/run/user/1000/.flatpak/com.discordapp.Discord/xdg-run"
        )));
        assert!(dirs.contains(&PathBuf::from("/run/user/1000/snap.discord")));
        assert_eq!(dirs.iter().filter(|d| d.as_os_str() == "/tmp").count(), 1);

        let same = unix_socket_dirs(
            Some(PathBuf::from("/run/user/1000")),
            Some(1000),
            std::iter::empty(),
        );
        assert_eq!(same.len(), dirs.len());
    }

    #[test]
    fn rejects_oversized_incoming_frame() {
        let mut pipe = MockPipe::new();
        pipe.incoming.extend(OP_FRAME.to_le_bytes());
        pipe.incoming
            .extend(((MAX_IPC_FRAME_BYTES + 1) as u32).to_le_bytes());
        let err = DiscordIpc::handshake(pipe, DEFAULT_DISCORD_APP_ID)
            .err()
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
