//! A generous head and a small rolling tail of a process's output, whatever its volume.

use std::collections::VecDeque;

use nerve_process::process::OutputStream;

const HEAD_MAX_BYTES: usize = 32 * 1024 * 1024;
const TAIL_MAX_BYTES: usize = 512 * 1024;

type Chunk = (OutputStream, Vec<u8>);

pub struct Capture {
    head: Vec<Chunk>,
    tail: VecDeque<Chunk>,
    head_max: usize,
    tail_max: usize,
    head_bytes: usize,
    tail_bytes: usize,
    total: u64,
}

impl Default for Capture {
    fn default() -> Self {
        Self::new(HEAD_MAX_BYTES, TAIL_MAX_BYTES)
    }
}

/// The kept bytes of each stream and of both in arrival order.
pub struct Snapshot {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub combined: Vec<u8>,
}

impl Capture {
    pub fn new(head_max: usize, tail_max: usize) -> Self {
        Self {
            head: Vec::new(),
            tail: VecDeque::new(),
            head_max,
            tail_max,
            head_bytes: 0,
            tail_bytes: 0,
            total: 0,
        }
    }

    pub fn push(&mut self, stream: OutputStream, mut data: Vec<u8>) {
        if data.is_empty() {
            return;
        }
        self.total += data.len() as u64;
        let room = self
            .head_max
            .saturating_sub(self.head_bytes)
            .min(data.len());
        let rest = data.split_off(room);
        if !data.is_empty() {
            self.head_bytes += data.len();
            self.head.push((stream, data));
        }
        if rest.is_empty() {
            return;
        }
        let kept = rest[rest.len().saturating_sub(self.tail_max)..].to_vec();
        self.tail_bytes += kept.len();
        self.tail.push_back((stream, kept));
        while self.tail_bytes > self.tail_max {
            let excess = self.tail_bytes - self.tail_max;
            let Some(first) = self.tail.front_mut() else {
                break;
            };
            if first.1.len() <= excess {
                self.tail_bytes -= first.1.len();
                self.tail.pop_front();
            } else {
                first.1.drain(..excess);
                self.tail_bytes -= excess;
            }
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let omitted = self
            .total
            .saturating_sub((self.head_bytes + self.tail_bytes) as u64);
        let marker = (omitted > 0)
            .then(|| format!("\n[{omitted} output bytes omitted by process retention]\n"));
        let join = |wanted: Option<OutputStream>| {
            let of = |chunk: &&Chunk| wanted.is_none_or(|stream| chunk.0 == stream);
            let head: Vec<&Chunk> = self.head.iter().filter(of).collect();
            let tail: Vec<&Chunk> = self.tail.iter().filter(of).collect();
            let mut out: Vec<u8> = Vec::new();
            head.iter().for_each(|c| out.extend_from_slice(&c.1));
            // A single stream is marked only where its own head and tail meet.
            if let Some(marker) = &marker
                && (wanted.is_none() || (!head.is_empty() && !tail.is_empty()))
            {
                out.extend_from_slice(marker.as_bytes());
            }
            tail.iter().for_each(|c| out.extend_from_slice(&c.1));
            out
        };
        Snapshot {
            stdout: join(Some(OutputStream::Stdout)),
            stderr: join(Some(OutputStream::Stderr)),
            combined: join(None),
        }
    }
}
