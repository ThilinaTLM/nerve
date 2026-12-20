use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;

use super::*;

struct Memory {
    bytes: Vec<u8>,
    asked: Mutex<Vec<(u64, u64)>>,
}

impl RangeSource for Memory {
    fn len(&self) -> u64 {
        self.bytes.len() as u64
    }
    fn content_type(&self) -> Option<String> {
        Some("video/mp4".into())
    }
    fn read_range(&self, start: u64, end: u64) -> io::Result<Vec<u8>> {
        self.asked.lock().unwrap().push((start, end));
        Ok(self.bytes[start as usize..(end as usize).min(self.bytes.len())].to_vec())
    }
}

fn memory() -> Arc<Memory> {
    Arc::new(Memory {
        bytes: (0..100u8).collect(),
        asked: Mutex::new(Vec::new()),
    })
}

/// One request on a fresh connection; the whole response as text.
fn request(url: &str, method: &str, path: Option<&str>, range: Option<&str>) -> Vec<u8> {
    let rest = url.strip_prefix("http://").unwrap();
    let (host, url_path) = rest.split_once('/').unwrap();
    let mut stream = TcpStream::connect(host).unwrap();
    let range = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
    write!(
        stream,
        "{method} /{} HTTP/1.1\r\nHost: {host}\r\n{range}Connection: close\r\n\r\n",
        path.unwrap_or(url_path)
    )
    .unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    buf
}

fn split(response: &[u8]) -> (String, Vec<u8>) {
    let at = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (
        String::from_utf8_lossy(&response[..at]).into_owned(),
        response[at + 4..].to_vec(),
    )
}

#[test]
fn path_is_64_random_hex_digits_and_unknown_paths_are_404() {
    let relay = Arc::new(Relay::default());
    let a = relay.register(memory()).unwrap();
    let b = relay.register(memory()).unwrap();
    let path = a.url().rsplit('/').next().unwrap();
    assert_eq!(path.len(), 64);
    assert!(path.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a.url(), b.url());
    assert!(a.url().starts_with("http://127.0.0.1:"));

    let head = |r: Vec<u8>| split(&r).0;
    assert!(head(request(a.url(), "GET", Some("nope"), None)).starts_with("HTTP/1.1 404"));
    assert!(head(request(a.url(), "GET", Some(""), None)).starts_with("HTTP/1.1 404"));
    assert!(head(request(a.url(), "GET", None, None)).starts_with("HTTP/1.1 200"));
    assert!(head(request(a.url(), "POST", None, None)).starts_with("HTTP/1.1 405"));
}

#[test]
fn range_requests_are_forwarded_to_the_source() {
    let relay = Arc::new(Relay::default());
    let source = memory();
    let handle = relay.register(source.clone()).unwrap();
    let (head, body) = split(&request(handle.url(), "GET", None, Some("bytes=10-19")));
    assert!(head.starts_with("HTTP/1.1 206"));
    assert!(head.contains("Content-Range: bytes 10-19/100"));
    assert!(head.contains("Content-Type: video/mp4"));
    assert_eq!(body, (10..20u8).collect::<Vec<_>>());
    assert_eq!(*source.asked.lock().unwrap(), vec![(10, 20)]);

    let (head, body) = split(&request(handle.url(), "GET", None, Some("bytes=-5")));
    assert!(head.contains("Content-Range: bytes 95-99/100"));
    assert_eq!(body, (95..100u8).collect::<Vec<_>>());

    let (head, _) = split(&request(handle.url(), "GET", None, Some("bytes=500-")));
    assert!(head.starts_with("HTTP/1.1 416"));
}

#[test]
fn head_has_length_and_no_body() {
    let relay = Arc::new(Relay::default());
    let source = memory();
    let handle = relay.register(source.clone()).unwrap();
    let (head, body) = split(&request(handle.url(), "HEAD", None, None));
    assert!(head.contains("Content-Length: 100"));
    assert!(head.contains("Accept-Ranges: bytes"));
    assert!(body.is_empty());
    assert!(source.asked.lock().unwrap().is_empty());
}

#[test]
fn path_dies_with_its_handle_and_listener_with_the_last() {
    let relay = Arc::new(Relay::default());
    let a = relay.register(memory()).unwrap();
    let b = relay.register(memory()).unwrap();
    let a_url = a.url().to_string();
    drop(a);
    assert!(
        split(&request(&a_url, "GET", None, None))
            .0
            .starts_with("HTTP/1.1 404")
    );
    assert!(
        split(&request(b.url(), "GET", None, None))
            .0
            .starts_with("HTTP/1.1 200")
    );
    assert!(relay.running());
    drop(b);
    assert!(!relay.running());
}

#[test]
fn range_parsing() {
    assert_eq!(parse_range("bytes=0-0", 10), Ok((0, 1)));
    assert_eq!(parse_range("bytes=5-", 10), Ok((5, 10)));
    assert_eq!(parse_range("bytes=2-999", 10), Ok((2, 10)));
    assert_eq!(parse_range("bytes=-3", 10), Ok((7, 10)));
    assert!(parse_range("bytes=10-", 10).is_err());
    assert!(parse_range("bytes=0-1,4-5", 10).is_err());
    assert!(parse_range("items=0-1", 10).is_err());
}
