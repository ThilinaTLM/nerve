//! Head and tail cuts of transcript text, counted in UTF-16 units.

use nerve_compat::utf16;

/// Default head/tail line and item count of transcript previews.
pub const PREVIEW_COUNT: usize = 6;
/// Shared public text budget of one transcript preview.
pub const MAX_PREVIEW_CHARS: usize = 8 * 1024;

#[derive(Debug, Clone, Default)]
pub struct Preview {
    pub value: Option<String>,
    pub hidden_lines: usize,
    pub hidden_chars: usize,
}

impl Preview {
    /// What the card shows as hidden.
    pub fn hidden(&self) -> usize {
        if self.hidden_lines > 0 {
            self.hidden_lines
        } else {
            self.hidden_chars
        }
    }
}

pub fn first_lines(text: Option<&str>, count: usize, max_chars: usize) -> Preview {
    let Some(text) = text else {
        return Preview::default();
    };
    let line_end = text
        .match_indices('\n')
        .nth(count - 1)
        .map_or(text.len(), |(at, _)| at);
    let value = utf16::slice(&text[..line_end], 0, Some(max_chars as i64));
    let hidden_chars =
        utf16::len(text).saturating_sub(utf16::len(&text[..line_end]).min(max_chars));
    let rest = &text[line_end..];
    let rest = rest.strip_prefix('\n').unwrap_or(rest);
    Preview {
        value: Some(value),
        // A final newline counts as one more line here.
        hidden_lines: if rest.is_empty() {
            0
        } else {
            rest.split('\n').count()
        },
        hidden_chars,
    }
}

pub fn last_lines(text: Option<&str>) -> Preview {
    let Some(text) = text else {
        return Preview::default();
    };
    let body = text.strip_suffix('\n').unwrap_or(text);
    let line_start = body
        .rmatch_indices('\n')
        .nth(PREVIEW_COUNT - 1)
        .map_or(0, |(at, _)| at + 1);
    let end = utf16::len(body);
    let start = utf16::len(&text[..line_start]).max(end.saturating_sub(MAX_PREVIEW_CHARS));
    // The lines before the kept ones, without the newline that ends them.
    let before = &text[..line_start.saturating_sub(1)];
    Preview {
        value: Some(utf16::slice(body, start as i64, None)),
        hidden_lines: if before.is_empty() {
            0
        } else {
            before.split('\n').count()
        },
        hidden_chars: start,
    }
}

/// Lines when any are hidden, else characters.
pub fn overflow_stats(previews: &[&Preview]) -> (usize, &'static str) {
    let lines: usize = previews.iter().map(|p| p.hidden_lines).sum();
    if lines > 0 {
        return (lines, "lines");
    }
    (previews.iter().map(|p| p.hidden_chars).sum(), "characters")
}
