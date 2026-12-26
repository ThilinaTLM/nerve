//! The streaming split: a stable prefix that is parsed once and a live tail.
//! Port of `ui-kit/src/lib/renderers/markdown/streaming-markdown.ts`.

/// The open code fence while scanning.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Fence {
    marker: u8,
    len: usize,
}

/// Every offset where the parsed prefix may end, ascending: the start of each
/// line following a blank line outside fenced code. Scans from `from`, which
/// must be a line start outside any fence (0, or an earlier boundary).
pub fn boundaries_from(source: &str, from: usize) -> Vec<usize> {
    let mut boundaries = Vec::new();
    let mut offset = from;
    let mut fence: Option<Fence> = None;

    while offset < source.len() {
        let newline = source[offset..].find('\n').map(|i| offset + i);
        let line_end = newline.unwrap_or(source.len());
        let next = newline.map_or(line_end, |n| n + 1);
        let line = &source[offset..line_end];

        if let Some((marker, len, rest)) = fence_marker(line) {
            match fence {
                None => fence = Some(Fence { marker, len }),
                Some(open)
                    if open.marker == marker && len >= open.len && rest.trim().is_empty() =>
                {
                    fence = None;
                }
                Some(_) => {}
            }
        }

        offset = next;
        if fence.is_none() && newline.is_some() && line.trim().is_empty() {
            boundaries.push(offset);
        }
    }
    boundaries
}

/// `^\s{0,3}(`{3,}|~{3,})`: the fence character, the run length and what
/// follows the run.
fn fence_marker(line: &str) -> Option<(u8, usize, &str)> {
    let indent = line
        .char_indices()
        .take_while(|(_, c)| c.is_whitespace())
        .take(3)
        .count();
    let rest = &line[line
        .char_indices()
        .nth(indent)
        .map_or(line.len(), |(i, _)| i)..];
    let marker = *rest.as_bytes().first()?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let len = rest.bytes().take_while(|&b| b == marker).count();
    (len >= 3).then(|| (marker, len, &rest[len..]))
}

/// The start of the live tail: the last boundary, or 0.
pub fn split(source: &str) -> usize {
    boundaries_from(source, 0).last().copied().unwrap_or(0)
}

#[cfg(test)]
#[path = "tests/stream.rs"]
mod tests;
