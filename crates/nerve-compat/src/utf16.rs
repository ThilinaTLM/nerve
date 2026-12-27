//! JavaScript string lengths and positions count UTF-16 code units.

/// `s.length`.
pub fn len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Number of code points (`[...s].length`), which Zod 4 uses for `min`, `max` and `length`.
pub fn code_point_len(s: &str) -> usize {
    s.chars().count()
}

/// Byte offset of UTF-16 offset `units`, rounded down to a character boundary and clamped
/// to the length of `s`.
pub fn byte_offset(s: &str, units: usize) -> usize {
    let mut seen = 0;
    for (index, c) in s.char_indices() {
        seen += c.len_utf16();
        if seen > units {
            return index;
        }
    }
    s.len()
}

/// UTF-16 offset of the byte offset `byte` (`match.index`), rounded down to a boundary.
pub fn unit_offset(s: &str, byte: usize) -> usize {
    let mut end = byte.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    len(&s[..end])
}

/// The longest prefix of at most `units` code units that does not split a surrogate pair.
pub fn truncate(s: &str, units: usize) -> &str {
    &s[..byte_offset(s, units)]
}

/// `s.slice(start, end)`: negative values count from the end, `None` means the end.
/// A half surrogate pair at a cut becomes U+FFFD.
pub fn slice(s: &str, start: i64, end: Option<i64>) -> String {
    let length = len(s) as i64;
    let resolve = |value: i64| {
        if value < 0 {
            value.saturating_add(length).max(0)
        } else {
            value.min(length)
        }
    };
    let start = resolve(start);
    let end = end.map_or(length, resolve);
    let mut out = String::new();
    let mut at = 0;
    for c in s.chars() {
        let next = at + c.len_utf16() as i64;
        if at >= end {
            break;
        }
        if at >= start && next <= end {
            out.push(c);
        } else if next > start && at < end && end > start {
            out.push('\u{fffd}');
        }
        at = next;
    }
    out
}
