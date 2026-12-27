//! Sizes as the TypeScript code counts them: bytes of UTF-8 and `\n`-separated lines.

use super::Block;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Measure {
    pub bytes: usize,
    pub lines: usize,
}

pub fn measure_text(text: &str) -> Measure {
    Measure {
        bytes: text.len(),
        lines: if text.is_empty() {
            0
        } else {
            text.split('\n').count()
        },
    }
}

pub fn measure_blocks(blocks: &[Block]) -> Measure {
    blocks
        .iter()
        .filter_map(Block::as_text)
        .map(measure_text)
        .fold(Measure::default(), |sum, next| Measure {
            bytes: sum.bytes + next.bytes,
            lines: sum.lines + next.lines,
        })
}

/// The first lines and characters that fit.
pub fn text_head(text: &str, max_bytes: usize, max_lines: usize) -> String {
    let mut result = String::new();
    if max_bytes == 0 || max_lines == 0 {
        return result;
    }
    for (used, line) in text.split('\n').enumerate() {
        if used >= max_lines {
            break;
        }
        let prefix = if result.is_empty() { "" } else { "\n" };
        let remaining = max_bytes.saturating_sub(result.len());
        if prefix.len() + line.len() <= remaining {
            result.push_str(prefix);
            result.push_str(line);
            continue;
        }
        if prefix.len() <= remaining {
            result.push_str(prefix);
            let room = remaining - prefix.len();
            result.push_str(&line[..line.floor_char_boundary(room)]);
        } else {
            // The loop over the line adds nothing, and the separator itself stays.
            result.push_str(prefix);
        }
        break;
    }
    result
}

/// The last lines and characters that fit.
pub fn text_tail(text: &str, max_bytes: usize, max_lines: usize) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    // `slice(-0)` keeps everything.
    let first = if max_lines == 0 {
        0
    } else {
        lines.len().saturating_sub(max_lines)
    };
    let joined = lines[first..].join("\n");
    let start = joined.ceil_char_boundary(joined.len().saturating_sub(max_bytes));
    joined[start..].to_owned()
}
