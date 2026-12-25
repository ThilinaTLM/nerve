//! A scripted GitHub: answers requests in order and records them.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::future::FutureExt;
use nerve_git::lanes::GitLanes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::github::api::GithubApi;

#[derive(Clone)]
pub(crate) struct Answer {
    pub status: u16,
    /// Only for request lines that contain it; for requests that race.
    pub path: &'static str,
    pub headers: Vec<(&'static str, &'static str)>,
    pub body: String,
}

pub(crate) fn answer(status: u16, body: impl ToString) -> Answer {
    Answer {
        status,
        path: "",
        headers: Vec::new(),
        body: body.to_string(),
    }
}

#[derive(Clone)]
pub(crate) struct Server {
    pub base: String,
    /// The head and body of every request.
    pub requests: Arc<Mutex<Vec<String>>>,
    pub tokens: Arc<AtomicUsize>,
}

async fn read_request(stream: &mut tokio::net::TcpStream) -> String {
    let mut data = Vec::new();
    let mut chunk = [0; 4096];
    loop {
        let text = String::from_utf8_lossy(&data).into_owned();
        if let Some(end) = text.find("\r\n\r\n") {
            let length: usize = text[..end]
                .to_lowercase()
                .lines()
                .find_map(|line| line.strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0);
            if data.len() >= end + 4 + length {
                return text;
            }
        }
        let read = stream.read(&mut chunk).await.expect("read");
        assert!(read > 0, "request cut off");
        data.extend_from_slice(&chunk[..read]);
    }
}

impl Server {
    pub async fn start(answers: Vec<Answer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("address"));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        let mut answers = VecDeque::from(answers);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let request = read_request(&mut stream).await;
                let line = request.lines().next().unwrap_or_default().to_string();
                log.lock().expect("log").push(request);
                let next = answers
                    .iter()
                    .position(|answer| line.contains(answer.path))
                    .and_then(|at| answers.remove(at))
                    .unwrap_or_else(|| answer(500, ""));
                let mut head = format!(
                    "HTTP/1.1 {} x\r\nconnection: close\r\ncontent-length: {}\r\n",
                    next.status,
                    next.body.len()
                );
                for (name, value) in &next.headers {
                    head.push_str(&format!("{name}: {value}\r\n"));
                }
                head.push_str("\r\n");
                head.push_str(&next.body);
                stream.write_all(head.as_bytes()).await.expect("write");
                stream.shutdown().await.ok();
            }
        });
        Self {
            base,
            requests,
            tokens: Arc::default(),
        }
    }

    /// A client of this server whose `gh` prints `token-1`, `token-2`, ...
    pub fn api(&self) -> GithubApi {
        let tokens = self.tokens.clone();
        GithubApi::new(
            GitLanes::default(),
            Arc::new(move |_, _| {
                let next = tokens.fetch_add(1, Ordering::SeqCst) + 1;
                async move { Ok(format!("token-{next}\n")) }.boxed()
            }),
            Some(self.base.clone()),
        )
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("log").clone()
    }
}
