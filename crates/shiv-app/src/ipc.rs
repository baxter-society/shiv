//! Linux Wayland compositor window-raising helpers (Hyprland, Sway, Niri).

#[cfg(target_os = "linux")]
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::time::Duration;

#[cfg(target_os = "linux")]
const COMPOSITOR_IO_TIMEOUT: Duration = Duration::from_millis(250);
#[cfg(target_os = "linux")]
const MAX_SWAY_RESPONSE_BYTES: usize = 64 * 1024;
#[cfg(target_os = "linux")]
const MAX_NIRI_RESPONSE_BYTES: usize = 256 * 1024;

/// Worker body: ask a supported Linux Wayland compositor to focus the window owned by `pid`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn try_raise_compositor_window(pid: u32) -> bool {
    if pid == 0 || std::env::var_os("FLATPAK_ID").is_some() {
        return false;
    }

    if let Some(sig) = std::env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .ok()
        .filter(|s| !s.is_empty())
    {
        let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        for path in hyprland_socket_paths(runtime_dir.as_deref(), &sig) {
            if focus_hyprland_at(&path, pid) {
                return true;
            }
        }
    }

    if let Some(sock) = std::env::var_os("SWAYSOCK").map(PathBuf::from)
        && sock.is_absolute()
        && focus_sway_at(&sock, pid)
    {
        return true;
    }

    if let Some(sock) = std::env::var_os("NIRI_SOCKET").map(PathBuf::from)
        && sock.is_absolute()
        && focus_niri_at(&sock, pid)
    {
        return true;
    }

    false
}

#[cfg(target_os = "linux")]
fn hyprland_socket_paths(runtime_dir: Option<&Path>, sig: &str) -> Vec<PathBuf> {
    if sig.is_empty()
        || sig == "."
        || sig == ".."
        || sig
            .bytes()
            .any(|b| b == b'/' || b == b'\\' || b < 0x20 || b == 0x7f)
    {
        return Vec::new();
    }
    let mut paths = Vec::with_capacity(2);
    if let Some(dir) = runtime_dir.filter(|p| p.is_absolute()) {
        paths.push(dir.join("hypr").join(sig).join(".socket.sock"));
    }
    paths.push(PathBuf::from("/tmp/hypr").join(sig).join(".socket.sock"));
    paths
}

/// Worker body: ask Hyprland over its Unix command socket to focus the window for `pid`.
#[cfg(target_os = "linux")]
fn focus_hyprland_at(socket_path: &Path, pid: u32) -> bool {
    use std::os::unix::net::UnixStream;

    let Ok(mut stream) = UnixStream::connect(socket_path) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(COMPOSITOR_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(COMPOSITOR_IO_TIMEOUT));
    let cmd = format!("dispatch focuswindow pid:{pid}");
    if stream.write_all(cmd.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut resp = [0_u8; 64];
    let n = stream.read(&mut resp).unwrap_or(0);
    resp[..n].starts_with(b"ok")
}

/// Worker body: ask Sway over its i3-IPC Unix socket to focus the window for `pid`.
#[cfg(target_os = "linux")]
fn focus_sway_at(socket_path: &Path, pid: u32) -> bool {
    use std::os::unix::net::UnixStream;

    let Ok(mut stream) = UnixStream::connect(socket_path) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(COMPOSITOR_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(COMPOSITOR_IO_TIMEOUT));

    let cmd = format!("[pid={pid}] focus");
    let Ok(cmd_len) = u32::try_from(cmd.len()) else {
        return false;
    };
    let mut frame = Vec::with_capacity(14 + cmd.len());
    frame.extend_from_slice(b"i3-ipc");
    frame.extend_from_slice(&cmd_len.to_ne_bytes());
    frame.extend_from_slice(&0_u32.to_ne_bytes());
    frame.extend_from_slice(cmd.as_bytes());
    if stream.write_all(&frame).is_err() || stream.flush().is_err() {
        return false;
    }

    let mut header = [0_u8; 14];
    if stream.read_exact(&mut header).is_err() || &header[..6] != b"i3-ipc" {
        return false;
    }
    let len_bytes: [u8; 4] = [header[6], header[7], header[8], header[9]];
    let Ok(resp_len) = usize::try_from(u32::from_ne_bytes(len_bytes)) else {
        return false;
    };
    if resp_len == 0 || resp_len > MAX_SWAY_RESPONSE_BYTES {
        return false;
    }
    let mut payload = vec![0_u8; resp_len];
    if stream.read_exact(&mut payload).is_err() {
        return false;
    }
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&payload) else {
        return false;
    };
    let Some(entries) = val.as_array() else {
        return false;
    };
    !entries.is_empty()
        && entries
            .iter()
            .all(|entry| entry.get("success").and_then(serde_json::Value::as_bool) == Some(true))
}

/// Worker body: send one newline-delimited JSON request to niri and parse its reply.
#[cfg(target_os = "linux")]
fn niri_request(socket_path: &Path, line: &str) -> Option<serde_json::Value> {
    use std::os::unix::net::UnixStream;

    let mut stream = UnixStream::connect(socket_path).ok()?;
    let _ = stream.set_read_timeout(Some(COMPOSITOR_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(COMPOSITOR_IO_TIMEOUT));
    stream.write_all(line.as_bytes()).ok()?;
    stream.flush().ok()?;

    let max_wire = u64::try_from(MAX_NIRI_RESPONSE_BYTES).unwrap_or(u64::MAX) + 1;
    let mut reader = BufReader::new(stream.take(max_wire));
    let mut resp = String::new();
    let n = reader.read_line(&mut resp).ok()?;
    if n == 0 || resp.len() > MAX_NIRI_RESPONSE_BYTES {
        return None;
    }
    serde_json::from_str(&resp).ok()
}

/// Worker body: ask niri over `$NIRI_SOCKET` to focus the window owned by `pid`.
#[cfg(target_os = "linux")]
fn focus_niri_at(socket_path: &Path, pid: u32) -> bool {
    let Some(windows) = niri_request(socket_path, "\"Windows\"\n") else {
        return false;
    };
    let target_pid = u64::from(pid);
    let Some(window_id) = windows
        .get("Ok")
        .and_then(|ok| ok.get("Windows"))
        .and_then(serde_json::Value::as_array)
        .and_then(|list| {
            list.iter().find_map(|w| {
                (w.get("pid").and_then(serde_json::Value::as_u64) == Some(target_pid))
                    .then(|| w.get("id").and_then(serde_json::Value::as_u64))
                    .flatten()
            })
        })
    else {
        return false;
    };
    let req = format!("{{\"Action\":{{\"FocusWindow\":{{\"id\":{window_id}}}}}}}\n");
    niri_request(socket_path, &req).is_some_and(|resp| resp.get("Ok").is_some())
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "linux")]
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn hyprland_socket_paths_validates_signature() {
        let runtime = Path::new("/run/user/1000");
        assert_eq!(
            hyprland_socket_paths(Some(runtime), "abc_123"),
            vec![
                PathBuf::from("/run/user/1000/hypr/abc_123/.socket.sock"),
                PathBuf::from("/tmp/hypr/abc_123/.socket.sock"),
            ]
        );
        assert_eq!(
            hyprland_socket_paths(Some(Path::new("relative/dir")), "abc"),
            vec![PathBuf::from("/tmp/hypr/abc/.socket.sock")]
        );
        for bad in ["", ".", "..", "a/b", r"a\b", "bad\nline", "bad\0sig"] {
            assert!(
                hyprland_socket_paths(Some(runtime), bad).is_empty(),
                "expected {bad:?} to be rejected"
            );
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn hyprland_focus_round_trip() {
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("hypr.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = std::thread::spawn(move || {
            for reply in [b"ok\n".as_slice(), b"Window not found\n".as_slice()] {
                let (mut stream, _) = listener.accept().unwrap();
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = [0_u8; 64];
                let n = stream.read(&mut buf).unwrap();
                assert_eq!(&buf[..n], b"dispatch focuswindow pid:4242");
                stream.write_all(reply).unwrap();
            }
        });

        assert!(focus_hyprland_at(&sock_path, 4242));
        assert!(!focus_hyprland_at(&sock_path, 4242));
        server.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sway_focus_round_trip() {
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("sway.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = std::thread::spawn(move || {
            for payload in [
                br#"[{"success":true}]"#.as_slice(),
                br#"[{"success":false,"error":"No match"}]"#.as_slice(),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut hdr = [0_u8; 14];
                stream.read_exact(&mut hdr).unwrap();
                assert_eq!(&hdr[..6], b"i3-ipc");
                let len = u32::from_ne_bytes([hdr[6], hdr[7], hdr[8], hdr[9]]) as usize;
                let msg_type = u32::from_ne_bytes([hdr[10], hdr[11], hdr[12], hdr[13]]);
                assert_eq!(msg_type, 0);
                let mut body = vec![0_u8; len];
                stream.read_exact(&mut body).unwrap();
                assert_eq!(body, b"[pid=5150] focus");

                let mut resp = Vec::new();
                resp.extend_from_slice(b"i3-ipc");
                resp.extend_from_slice(&u32::try_from(payload.len()).unwrap().to_ne_bytes());
                resp.extend_from_slice(&0_u32.to_ne_bytes());
                resp.extend_from_slice(payload);
                stream.write_all(&resp).unwrap();
            }
        });

        assert!(focus_sway_at(&sock_path, 5150));
        assert!(!focus_sway_at(&sock_path, 5150));
        server.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn niri_focus_round_trip() {
        use std::os::unix::net::UnixListener;

        let dir = tempfile::tempdir().unwrap();
        let sock_path = dir.path().join("niri.sock");
        let listener = UnixListener::bind(&sock_path).unwrap();

        let server = std::thread::spawn(move || {
            {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req = String::new();
                reader.read_line(&mut req).unwrap();
                assert_eq!(req, "\"Windows\"\n");
                stream
                    .write_all(br#"{"Ok":{"Windows":[{"id":42,"pid":7777}]}}"#)
                    .unwrap();
                stream.write_all(b"\n").unwrap();
            }
            {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req = String::new();
                reader.read_line(&mut req).unwrap();
                assert_eq!(req, "{\"Action\":{\"FocusWindow\":{\"id\":42}}}\n");
                stream.write_all(b"{\"Ok\":\"Handled\"}\n").unwrap();
            }
            {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut req = String::new();
                reader.read_line(&mut req).unwrap();
                assert_eq!(req, "\"Windows\"\n");
                stream
                    .write_all(br#"{"Ok":{"Windows":[{"id":42,"pid":7777}]}}"#)
                    .unwrap();
                stream.write_all(b"\n").unwrap();
            }
        });

        assert!(focus_niri_at(&sock_path, 7777));
        assert!(!focus_niri_at(&sock_path, 9999));
        server.join().unwrap();
    }
}
