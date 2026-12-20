//! The bracket pair at the cursor. A plain scan over `()[]{}` that counts
//! nesting of the same pair; brackets inside strings and comments count too,
//! which is wrong rarely enough for a highlight.

/// The byte offsets of the brackets paired at `offset`: the bracket just
/// before the cursor is tried first, then the one just after it (as
/// CodeMirror does). The first offset is the one next to the cursor.
pub fn matching_pair(text: &str, offset: usize) -> Option<(usize, usize)> {
    let before = text[..offset]
        .chars()
        .next_back()
        .map(|c| (offset - c.len_utf8(), c));
    let after = text[offset..].chars().next().map(|c| (offset, c));
    [before, after]
        .into_iter()
        .flatten()
        .find_map(|(at, c)| partner(text, at, c).map(|other| (at, other)))
}

fn partner(text: &str, at: usize, c: char) -> Option<usize> {
    let (open, close, forward) = match c {
        '(' => ('(', ')', true),
        '[' => ('[', ']', true),
        '{' => ('{', '}', true),
        ')' => ('(', ')', false),
        ']' => ('[', ']', false),
        '}' => ('{', '}', false),
        _ => return None,
    };
    let mut depth = 0usize;
    if forward {
        for (i, ch) in text[at..].char_indices() {
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    return Some(at + i);
                }
            }
        }
    } else {
        for (i, ch) in text[..at + 1].char_indices().rev() {
            if ch == close {
                depth += 1;
            } else if ch == open {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
        }
    }
    None
}
