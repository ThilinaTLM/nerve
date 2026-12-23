//! The loopback relay ffmpeg reads from (media.md, "Reading the file").
//!
//! ffmpeg runs on the client, the file on the daemon's machine. The daemon's
//! token must not appear on ffmpeg's command line, where other local users
//! can read it, so ffmpeg gets `http://127.0.0.1:<port>/<random path>` and
//! this relay answers from a [`RangeSource`] (whose daemon-backed
//! implementation adds the token).
//!
//! One listener serves every open video. Each gets its own random 32-byte
//! (64 hex digits) path; any other path is a 404. Dropping a
//! [`RelayHandle`] revokes its path, and the listener stops with the last one.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::source::RangeSource;

/// Largest slice read from the source at once.
const CHUNK: u64 = 1024 * 1024;
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_HEADER_BYTES: usize = 16 * 1024;

struct Listener {
    port: u16,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct State {
    routes: HashMap<String, Arc<dyn RangeSource>>,
    listener: Option<Listener>,
}

#[derive(Default)]
pub struct Relay {
    state: Mutex<State>,
}

/// A registered file. The URL works until this is dropped.
pub struct RelayHandle {
    relay: Arc<Relay>,
    path: String,
    url: String,
}

impl RelayHandle {
    pub fn url(&self) -> &str {
        &self.url
    }
}

impl Drop for RelayHandle {
    fn drop(&mut self) {
        self.relay.unregister(&self.path);
    }
}

impl Relay {
    /// The relay of this process.
    pub fn global() -> Arc<Relay> {
        static GLOBAL: Mutex<Option<Arc<Relay>>> = Mutex::new(None);
        GLOBAL
            .lock()
            .unwrap()
            .get_or_insert_with(|| Arc::new(Relay::default()))
            .clone()
    }

    /// Serves `source` at a new random path, starting the listener when it
    /// is the first.
    pub fn register(self: &Arc<Self>, source: Arc<dyn RangeSource>) -> io::Result<RelayHandle> {
        let mut path_bytes = [0u8; 32];
        getrandom::fill(&mut path_bytes).map_err(|e| io::Error::other(e.to_string()))?;
        let path: String = path_bytes.iter().map(|b| format!("{b:02x}")).collect();
        let mut state = self.state.lock().unwrap();
        if state.listener.is_none() {
            state.listener = Some(self.spawn_listener()?);
        }
        let port = state.listener.as_ref().map(|l| l.port).unwrap_or(0);
        state.routes.insert(path.clone(), source);
        Ok(RelayHandle {
            relay: self.clone(),
            url: format!("http://127.0.0.1:{port}/{path}"),
            path,
        })
    }

    fn unregister(&self, path: &str) {
        let mut state = self.state.lock().unwrap();
        state.routes.remove(path);
        if state.routes.is_empty()
            && let Some(listener) = state.listener.take()
        {
            listener.stop.store(true, Ordering::SeqCst);
            // Wakes the blocked `accept`.
            let _ = TcpStream::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, listener.port)));
        }
    }

    fn spawn_listener(self: &Arc<Self>) -> io::Result<Listener> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = socket.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let relay = self.clone();
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("media-relay".into())
            .spawn(move || {
                for stream in socket.incoming() {
                    if flag.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(stream) = stream else { continue };
                    let relay = relay.clone();
                    let _ = std::thread::Builder::new()
                        .name("media-relay-conn".into())
                        .spawn(move || {
                            let _ = relay.serve(stream);
                        });
                }
            })?;
        Ok(Listener { port, stop })
    }

    fn source_for(&self, path: &str) -> Option<Arc<dyn RangeSource>> {
        self.state.lock().unwrap().routes.get(path).cloned()
    }

    /// Whether a listener is running (tests).
    #[cfg(test)]
    fn running(&self) -> bool {
        self.state.lock().unwrap().listener.is_some()
    }

    /// Answers requests on one connection until the client closes it.
    fn serve(&self, stream: TcpStream) -> io::Result<()> {
        stream.set_read_timeout(Some(IDLE_TIMEOUT))?;
        let mut out = stream.try_clone()?;
        let mut reader = BufReader::new(stream);
        loop {
            let Some(request) = read_request(&mut reader)? else {
                return Ok(());
            };
            let keep = self.respond(&request, &mut out)?;
            if !keep {
                return Ok(());
            }
        }
    }

    fn respond(&self, request: &Request, out: &mut impl Write) -> io::Result<bool> {
        let head_only = match request.method.as_str() {
            "GET" => false,
            "HEAD" => true,
            _ => {
                write_status(out, 405, "Method Not Allowed", &[])?;
                return Ok(false);
            }
        };
        let path = request.target.trim_start_matches('/');
        let Some(source) = self.source_for(path) else {
            write_status(out, 404, "Not Found", &[])?;
            return Ok(false);
        };
        let len = source.len();
        let content_type = source
            .content_type()
            .unwrap_or_else(|| "application/octet-stream".into());
        let (status, start, end) = match request.range.as_deref() {
            None => (200, 0, len),
            Some(h) => match parse_range(h, len) {
                Ok((s, e)) => (206, s, e),
                Err(()) => {
                    let range = format!("Content-Range: bytes */{len}");
                    write_status(out, 416, "Range Not Satisfiable", &[&range])?;
                    return Ok(true);
                }
            },
        };
        let mut headers = vec![
            format!("Content-Type: {content_type}"),
            "Accept-Ranges: bytes".into(),
            format!("Content-Length: {}", end - start),
        ];
        if status == 206 {
            headers.push(format!(
                "Content-Range: bytes {start}-{}/{len}",
                end.saturating_sub(1)
            ));
        }
        let refs: Vec<&str> = headers.iter().map(String::as_str).collect();
        write_status(
            out,
            status,
            if status == 206 {
                "Partial Content"
            } else {
                "OK"
            },
            &refs,
        )?;
        if head_only {
            return Ok(true);
        }
        let mut at = start;
        while at < end {
            let to = (at + CHUNK).min(end);
            let bytes = source.read_range(at, to)?;
            if bytes.is_empty() {
                // The file shrank: close so the client sees a short body.
                return Ok(false);
            }
            out.write_all(&bytes)?;
            at += bytes.len() as u64;
        }
        out.flush()?;
        Ok(true)
    }
}

fn write_status(out: &mut impl Write, code: u16, reason: &str, headers: &[&str]) -> io::Result<()> {
    write!(out, "HTTP/1.1 {code} {reason}\r\n")?;
    for h in headers {
        write!(out, "{h}\r\n")?;
    }
    if code >= 400 && !headers.iter().any(|h| h.starts_with("Content-Length")) {
        write!(out, "Content-Length: 0\r\n")?;
    }
    write!(out, "Connection: keep-alive\r\n\r\n")?;
    out.flush()
}

pub struct Request {
    pub method: String,
    pub target: String,
    pub range: Option<String>,
}

/// Reads one request head; `None` when the client closed the connection.
fn read_request(reader: &mut impl BufRead) -> io::Result<Option<Request>> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad request line",
        ));
    };
    let (method, target) = (method.to_string(), target.to_string());
    let mut range = None;
    let mut total = line.len();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        total += n;
        if n == 0 || total > MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "bad request"));
        }
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("range")
        {
            range = Some(value.trim().to_string());
        }
    }
    Ok(Some(Request {
        method,
        target,
        range,
    }))
}

/// `bytes=a-b`, `bytes=a-` and `bytes=-n` as a half-open range within `len`.
pub fn parse_range(header: &str, len: u64) -> Result<(u64, u64), ()> {
    let spec = header.trim().strip_prefix("bytes=").ok_or(())?;
    if spec.contains(',') {
        return Err(());
    }
    let (from, to) = spec.split_once('-').ok_or(())?;
    let (start, end) = match (from.trim(), to.trim()) {
        ("", n) => {
            let n: u64 = n.parse().map_err(|_| ())?;
            (len.saturating_sub(n), len)
        }
        (s, "") => (s.parse().map_err(|_| ())?, len),
        (s, e) => {
            let e: u64 = e.parse().map_err(|_| ())?;
            (s.parse().map_err(|_| ())?, (e + 1).min(len))
        }
    };
    if start >= len || start >= end {
        return Err(());
    }
    Ok((start, end))
}

#[cfg(test)]
#[path = "tests/relay.rs"]
mod tests;
