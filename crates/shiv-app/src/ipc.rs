//! Authenticated loopback single-instance IPC for forwarding 1-click URI links
//! to an already-running Shiv window.

use std::collections::hash_map::RandomState;
use std::fs;
use std::hash::{BuildHasher as _, Hasher as _};
use std::io::{self, BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

const MAX_ENDPOINT_BYTES: usize = 4096;
const MAX_REQUEST_BYTES: usize = 8192;
const MAX_URI_BYTES: usize = 2048;
const MAX_ACTIVATION_TOKEN_BYTES: usize = 1024;
const ACTIVATION_TOKEN_HEADER: &str = "x-shiv-activation-token";
const IO_TIMEOUT: Duration = Duration::from_millis(500);
const TOKEN_HEX_LEN: usize = 64;
#[cfg(target_os = "linux")]
const COMPOSITOR_IO_TIMEOUT: Duration = Duration::from_millis(250);
#[cfg(target_os = "linux")]
const MAX_SWAY_RESPONSE_BYTES: usize = 64 * 1024;
#[cfg(target_os = "linux")]
const MAX_NIRI_RESPONSE_BYTES: usize = 256 * 1024;

type UriCallback = Arc<dyn Fn(String, Option<String>) + Send + Sync + 'static>;
type FocusCallback = Arc<dyn Fn(Option<String>) + Send + Sync + 'static>;

/// Process-lifetime OS lock preventing multiple interactive Shiv windows at once.
pub struct SingleInstanceGuard {
    _file: fs::File,
    _lock_path: PathBuf,
}

/// Outcome of trying to claim the single-instance lock.
#[derive(Debug)]
pub enum AcquireError {
    AlreadyRunning,
    Io(io::Error),
}

impl SingleInstanceGuard {
    /// Worker body: acquire an exclusive non-blocking lock on Shiv's instance lock file.
    ///
    /// # Errors
    ///
    /// Returns [`AcquireError::AlreadyRunning`] if another live Shiv process holds the lock,
    /// or [`AcquireError::Io`] on filesystem errors.
    pub fn acquire() -> Result<Self, AcquireError> {
        let Some(path) = default_lock_path() else {
            return Err(AcquireError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                "no cache directory available for instance lock",
            )));
        };
        Self::acquire_at(path)
    }

    /// Worker body: acquire an exclusive non-blocking lock at `lock_path`.
    ///
    /// # Errors
    ///
    /// Returns [`AcquireError::AlreadyRunning`] if another live process holds `lock_path`,
    /// or [`AcquireError::Io`] on filesystem errors.
    pub fn acquire_at(lock_path: PathBuf) -> Result<Self, AcquireError> {
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent).map_err(AcquireError::Io)?;
        }
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(AcquireError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(Self {
                _file: file,
                _lock_path: lock_path,
            }),
            Err(fs::TryLockError::WouldBlock) => Err(AcquireError::AlreadyRunning),
            Err(fs::TryLockError::Error(err)) => Err(AcquireError::Io(err)),
        }
    }
}

/// Running loopback server accepting authenticated `POST /uri` and `POST /focus` forwards.
pub struct InstanceServer {
    port: u16,
    token: String,
    endpoint_path: PathBuf,
    shutdown: Arc<AtomicBool>,
}

impl Drop for InstanceServer {
    /// Worker body: signal accept thread shutdown and clean up our endpoint file.
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let addr = SocketAddr::from(([127, 0, 0, 1], self.port));
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(150));
        if let Some((port, token)) = read_endpoint(&self.endpoint_path)
            && port == self.port
            && ct_eq(token.as_bytes(), self.token.as_bytes())
        {
            let _ = fs::remove_file(&self.endpoint_path);
        }
    }
}

impl InstanceServer {
    /// Worker body: bind loopback single-instance IPC in Shiv's cache directory.
    ///
    /// # Errors
    ///
    /// Returns [`io::Error`] when no cache directory is available or binding fails.
    pub fn start(on_uri: UriCallback) -> io::Result<Arc<Self>> {
        Self::start_with_focus(on_uri, Arc::new(|_| {}))
    }

    /// Worker body: bind loopback single-instance IPC with both URI and focus handlers.
    ///
    /// # Errors
    ///
    /// Returns [`io::Error`] when no cache directory is available or binding fails.
    pub fn start_with_focus(on_uri: UriCallback, on_focus: FocusCallback) -> io::Result<Arc<Self>> {
        let Some(path) = default_endpoint_path() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "no cache directory available for instance IPC",
            ));
        };
        Self::start_at_with_focus(path, on_uri, on_focus)
    }

    /// Worker body: bind loopback single-instance IPC and record descriptor at `endpoint_path`.
    ///
    /// # Errors
    ///
    /// Returns [`io::Error`] when creating the directory, writing the endpoint file,
    /// binding `127.0.0.1:0`, or spawning the listener thread fails.
    pub fn start_at(endpoint_path: PathBuf, on_uri: UriCallback) -> io::Result<Arc<Self>> {
        Self::start_at_with_focus(endpoint_path, on_uri, Arc::new(|_| {}))
    }

    /// Worker body: bind loopback single-instance IPC with both URI and focus callbacks.
    ///
    /// # Errors
    ///
    /// Returns [`io::Error`] when creating the directory, writing the endpoint file,
    /// binding `127.0.0.1:0`, or spawning the listener thread fails.
    pub fn start_at_with_focus(
        endpoint_path: PathBuf,
        on_uri: UriCallback,
        on_focus: FocusCallback,
    ) -> io::Result<Arc<Self>> {
        if let Some(parent) = endpoint_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))?;
        let port = listener.local_addr()?.port();
        let token = generate_token();
        write_endpoint(&endpoint_path, port, &token)?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let thread_shutdown = Arc::clone(&shutdown);
        let expected_token = token.clone();
        std::thread::Builder::new()
            .name("shiv-instance-ipc".into())
            .spawn(move || {
                accept_loop(
                    &listener,
                    &thread_shutdown,
                    &expected_token,
                    &on_uri,
                    &on_focus,
                );
            })?;

        Ok(Arc::new(Self {
            port,
            token,
            endpoint_path,
            shutdown,
        }))
    }

    /// Bound loopback port for tests and diagnostics.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }
}

fn sanitize_activation_token(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > MAX_ACTIVATION_TOKEN_BYTES
        || trimmed.bytes().any(|b| b < 0x20 || b == 0x7f)
    {
        return None;
    }
    Some(trimmed)
}

fn current_activation_token() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
            .into_iter()
            .find_map(|key| {
                let raw = std::env::var(key).ok()?;
                sanitize_activation_token(&raw).map(str::to_owned)
            })
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// Worker body: attempt to forward `uri` to a running Shiv instance via the default endpoint.
#[must_use]
pub fn try_forward_uri(uri: &str) -> bool {
    let Some(path) = default_endpoint_path() else {
        return false;
    };
    let token = current_activation_token();
    try_forward_uri_at_with_token(&path, uri, token.as_deref())
}

/// Worker body: attempt to forward `uri` to an instance registered at `endpoint_path`.
#[must_use]
pub fn try_forward_uri_at(endpoint_path: &Path, uri: &str) -> bool {
    try_forward_uri_at_with_token(endpoint_path, uri, None)
}

/// Worker body: attempt to forward `uri` with an optional Linux activation token to `endpoint_path`.
#[must_use]
pub fn try_forward_uri_at_with_token(
    endpoint_path: &Path,
    uri: &str,
    activation_token: Option<&str>,
) -> bool {
    let trimmed = uri.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URI_BYTES || trimmed.chars().any(char::is_control)
    {
        return false;
    }
    post_ipc_command(endpoint_path, "/uri", trimmed, activation_token)
}

/// Worker body: ask an already-running Shiv instance to focus its window.
#[must_use]
pub fn try_focus_existing() -> bool {
    let Some(path) = default_endpoint_path() else {
        return false;
    };
    let token = current_activation_token();
    try_focus_existing_at_with_token(&path, token.as_deref())
}

/// Worker body: ask the Shiv instance registered at `endpoint_path` to focus its window.
#[must_use]
pub fn try_focus_existing_at(endpoint_path: &Path) -> bool {
    try_focus_existing_at_with_token(endpoint_path, None)
}

/// Worker body: ask the Shiv instance at `endpoint_path` to focus with an optional activation token.
#[must_use]
pub fn try_focus_existing_at_with_token(
    endpoint_path: &Path,
    activation_token: Option<&str>,
) -> bool {
    post_ipc_command(endpoint_path, "/focus", "", activation_token)
}

/// Worker body: send an authenticated `POST` command to an active IPC endpoint.
fn post_ipc_command(
    endpoint_path: &Path,
    route: &str,
    body: &str,
    activation_token: Option<&str>,
) -> bool {
    let Some((port, token)) = read_endpoint(endpoint_path) else {
        return false;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    let token_line = activation_token
        .and_then(sanitize_activation_token)
        .map_or_else(String::new, |tok| {
            format!("X-Shiv-Activation-Token: {tok}\r\n")
        });
    let req = format!(
        "POST {route} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nX-Shiv-Token: {token}\r\n{token_line}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if stream.write_all(req.as_bytes()).is_err() || stream.flush().is_err() {
        return false;
    }
    let mut resp = [0_u8; 64];
    let n = stream.read(&mut resp).unwrap_or(0);
    resp[..n].starts_with(b"HTTP/1.1 200")
}

fn default_endpoint_path() -> Option<PathBuf> {
    shiv_core::cache_dir().map(|d| d.join("instance.json"))
}

fn default_lock_path() -> Option<PathBuf> {
    shiv_core::cache_dir().map(|d| d.join("instance.lock"))
}

/// Worker body: generate a 64-hex-char per-session bearer token.
fn generate_token() -> String {
    let mut bytes = [0_u8; 32];
    #[cfg(unix)]
    let filled = fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    #[cfg(not(unix))]
    let filled = false;

    if !filled {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        for (idx, chunk) in bytes.as_chunks_mut::<8>().0.iter_mut().enumerate() {
            let mut h = RandomState::new().build_hasher();
            h.write_u128(nanos);
            h.write_u32(std::process::id());
            h.write_usize(idx);
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
    }

    let mut out = String::with_capacity(TOKEN_HEX_LEN);
    for b in bytes {
        use std::fmt::Write as _;
        write!(out, "{b:02x}").ok();
    }
    out
}

/// Worker body: write endpoint JSON atomically with restricted permissions on Unix.
fn write_endpoint(path: &Path, port: u16, token: &str) -> io::Result<()> {
    let payload = format!(
        "{{\"port\":{port},\"token\":\"{token}\",\"pid\":{}}}\n",
        std::process::id()
    );
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".instance.shiv-{}-{seq}.tmp", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(payload.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Worker body: read and validate `(port, token)` from `endpoint_path`.
fn read_endpoint(path: &Path) -> Option<(u16, String)> {
    let file = fs::File::open(path).ok()?;
    let mut raw = String::new();
    file.take(u64::try_from(MAX_ENDPOINT_BYTES).unwrap_or(u64::MAX) + 1)
        .read_to_string(&mut raw)
        .ok()?;
    if raw.len() > MAX_ENDPOINT_BYTES {
        return None;
    }
    let port_val = extract_json_u16(&raw, "\"port\":")?;
    if port_val == 0 {
        return None;
    }
    let token = extract_json_hex_token(&raw, "\"token\":\"")?;
    Some((port_val, token))
}

fn extract_json_u16(raw: &str, key: &str) -> Option<u16> {
    let after = raw.split_once(key)?.1.trim_start();
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

fn extract_json_hex_token(raw: &str, key: &str) -> Option<String> {
    let after = raw.split_once(key)?.1;
    let end = after.find('"')?;
    let token = &after[..end];
    if token.len() == TOKEN_HEX_LEN && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_owned())
    } else {
        None
    }
}

/// Worker body: accept incoming loopback connections until `shutdown` is set.
fn accept_loop(
    listener: &TcpListener,
    shutdown: &AtomicBool,
    expected_token: &str,
    on_uri: &UriCallback,
    on_focus: &FocusCallback,
) {
    for stream in listener.incoming() {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let Ok(mut sock) = stream else {
            continue;
        };
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        let _ = sock.set_read_timeout(Some(IO_TIMEOUT));
        let _ = sock.set_write_timeout(Some(IO_TIMEOUT));
        handle_client(&mut sock, expected_token, on_uri, on_focus);
    }
}

/// Worker body: validate `POST /uri` or `POST /focus`, bearer token, and dispatch callback.
fn handle_client(
    stream: &mut TcpStream,
    expected_token: &str,
    on_uri: &UriCallback,
    on_focus: &FocusCallback,
) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let max_wire = u64::try_from(MAX_REQUEST_BYTES + 1).unwrap_or(u64::MAX);
    let mut reader = BufReader::new(cloned.take(max_wire));
    let Some(req) = read_request(&mut reader) else {
        let _ = write_http_response(stream, 400, "Bad Request");
        return;
    };
    let Some(token) = req.token else {
        let _ = write_http_response(stream, 403, "Forbidden");
        return;
    };
    if !ct_eq(token.as_bytes(), expected_token.as_bytes()) {
        let _ = write_http_response(stream, 403, "Forbidden");
        return;
    }
    match req.action {
        IpcAction::Uri(uri) => {
            if uri.is_empty() || uri.len() > MAX_URI_BYTES || uri.chars().any(char::is_control) {
                let _ = write_http_response(stream, 400, "Invalid URI");
                return;
            }
            on_uri(uri, req.activation_token);
        }
        IpcAction::Focus => on_focus(req.activation_token),
    }
    let _ = write_http_response(stream, 200, "OK");
}

enum IpcAction {
    Uri(String),
    Focus,
}

struct ParsedRequest {
    token: Option<String>,
    activation_token: Option<String>,
    action: IpcAction,
}

/// Worker body: read bounded HTTP/1.1 `POST /uri` or `POST /focus` request.
fn read_request<R: io::Read>(reader: &mut BufReader<R>) -> Option<ParsedRequest> {
    let mut total_read = 0usize;
    let mut line = String::new();
    let n = reader.read_line(&mut line).ok()?;
    if n == 0 || n > MAX_REQUEST_BYTES {
        return None;
    }
    total_read += n;
    let mut parts = line.split_whitespace();
    if parts.next()? != "POST" {
        return None;
    }
    let route = match parts.next()? {
        "/uri" => "/uri",
        "/focus" => "/focus",
        _ => return None,
    };

    let mut token = None;
    let mut activation_token = None;
    let mut content_len: Option<usize> = None;
    loop {
        line.clear();
        let n = reader.read_line(&mut line).ok()?;
        total_read = total_read.saturating_add(n);
        if n == 0 || total_read > MAX_REQUEST_BYTES {
            return None;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            let header_name = name.trim();
            if header_name.eq_ignore_ascii_case("x-shiv-token") {
                token = Some(val.trim().to_owned());
            } else if header_name.eq_ignore_ascii_case(ACTIVATION_TOKEN_HEADER) {
                activation_token = sanitize_activation_token(val).map(str::to_owned);
            } else if header_name.eq_ignore_ascii_case("content-length") {
                content_len = val.trim().parse().ok();
            }
        }
    }

    if route == "/focus" {
        let len = content_len.unwrap_or(0);
        if len > MAX_URI_BYTES {
            return None;
        }
        if len > 0 {
            let mut body = vec![0_u8; len];
            reader.read_exact(&mut body).ok()?;
        }
        return Some(ParsedRequest {
            token,
            activation_token,
            action: IpcAction::Focus,
        });
    }

    let len = content_len?;
    if len == 0 || len > MAX_URI_BYTES {
        return None;
    }
    let mut body = vec![0_u8; len];
    reader.read_exact(&mut body).ok()?;
    let uri = String::from_utf8(body).ok()?.trim().to_owned();
    Some(ParsedRequest {
        token,
        activation_token,
        action: IpcAction::Uri(uri),
    })
}

/// Worker body: write a minimal HTTP/1.1 status response.
fn write_http_response(stream: &mut TcpStream, status: u16, msg: &str) -> io::Result<()> {
    let resp = format!(
        "HTTP/1.1 {status} {msg}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
        msg.len()
    );
    stream.write_all(resp.as_bytes())?;
    stream.flush()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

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
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn forward_round_trip_delivers_uri_and_rejects_bad_requests() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = dir.path().join("instance.json");
        let (tx, rx) = mpsc::channel();
        let server = InstanceServer::start_at(
            endpoint.clone(),
            Arc::new(move |uri, token| {
                let _ = tx.send((uri, token));
            }),
        )
        .unwrap();

        let uri = "deadlock-mod-manager:https://gamebanana.com/dl/9,Mod,650634";
        assert!(try_forward_uri_at_with_token(
            &endpoint,
            uri,
            Some("xdg-tok-1")
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            (uri.to_owned(), Some("xdg-tok-1".to_owned()))
        );

        // Unsafe activation tokens (control bytes / oversized) are stripped, not injected.
        assert!(try_forward_uri_at_with_token(
            &endpoint,
            uri,
            Some("tok\r\nX-Injected: 1")
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            (uri.to_owned(), None)
        );
        let oversized_tok = "x".repeat(MAX_ACTIVATION_TOKEN_BYTES + 1);
        assert!(try_forward_uri_at_with_token(
            &endpoint,
            uri,
            Some(&oversized_tok)
        ));
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            (uri.to_owned(), None)
        );

        // Wrong token is rejected with 403 and never invokes the callback.
        let addr = SocketAddr::from(([127, 0, 0, 1], server.port()));
        let mut sock = TcpStream::connect(addr).unwrap();
        sock.write_all(
            b"POST /uri HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Shiv-Token: bad\r\nContent-Length: 4\r\n\r\nhttp",
        )
        .unwrap();
        let mut buf = [0_u8; 64];
        let n = sock.read(&mut buf).unwrap();
        assert!(buf[..n].starts_with(b"HTTP/1.1 403"));
        assert!(rx.try_recv().is_err());

        // Oversized or control-char URIs are refused cleanly.
        assert!(!try_forward_uri_at(&endpoint, "a\nb"));
        assert!(!try_forward_uri_at(
            &endpoint,
            &"x".repeat(MAX_URI_BYTES + 1)
        ));

        // Oversized request line without `\n` is bounded and rejected cleanly.
        let mut spam = TcpStream::connect(addr).unwrap();
        let _ = spam.write_all(&vec![b'A'; MAX_REQUEST_BYTES + 64]);
        let mut buf2 = [0_u8; 64];
        let n2 = spam.read(&mut buf2).unwrap_or(0);
        assert!(n2 == 0 || buf2[..n2].starts_with(b"HTTP/1.1 400"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&endpoint).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        drop(server);
        assert!(!endpoint.exists(), "Drop must remove endpoint file");
        assert!(!try_forward_uri_at(&endpoint, uri));
    }

    #[test]
    fn focus_and_single_instance_lock_prevent_duplicate_instances() {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = dir.path().join("instance.json");
        let lock_path = dir.path().join("instance.lock");

        let guard = SingleInstanceGuard::acquire_at(lock_path.clone()).expect("primary lock");
        assert!(matches!(
            SingleInstanceGuard::acquire_at(lock_path.clone()),
            Err(AcquireError::AlreadyRunning)
        ));

        let (ftx, frx) = mpsc::channel();
        let _server = InstanceServer::start_at_with_focus(
            endpoint.clone(),
            Arc::new(|_, _| {}),
            Arc::new(move |token| {
                let _ = ftx.send(token);
            }),
        )
        .unwrap();

        assert!(try_focus_existing_at(&endpoint));
        assert_eq!(
            frx.recv_timeout(Duration::from_secs(2)).expect("focus"),
            None
        );

        assert!(try_focus_existing_at_with_token(
            &endpoint,
            Some("xdg-focus-token")
        ));
        assert_eq!(
            frx.recv_timeout(Duration::from_secs(2))
                .expect("focus token"),
            Some("xdg-focus-token".to_owned())
        );

        drop(guard);
        assert!(SingleInstanceGuard::acquire_at(lock_path).is_ok());
    }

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
            // 1. Windows query -> FocusWindow action for pid 7777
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
            // 2. Windows query for missing pid 9999 -> false without FocusWindow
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
