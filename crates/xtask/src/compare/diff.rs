//! Differences between two normalized captures, and the approved ones.

use serde_json::Value;

use super::scenario::Approval;

#[derive(Debug)]
pub struct Difference {
    pub at: String,
    pub reference: String,
    pub candidate: String,
}

/// `*` matches one segment, a final `**` the rest.
pub fn selects(pattern: &str, path: &str) -> bool {
    let mut path = path.split('/');
    for part in pattern.split('/') {
        if part == "**" {
            return true;
        }
        match path.next() {
            Some(segment) if part == "*" || part == segment => {}
            _ => return false,
        }
    }
    path.next().is_none()
}

fn show(value: Option<&Value>) -> String {
    match value {
        None => "(absent)".to_owned(),
        Some(Value::String(text)) => text.clone(),
        Some(value) => value.to_string(),
    }
}

pub fn compare(at: &str, reference: &Value, candidate: &Value, into: &mut Vec<Difference>) {
    if reference == candidate {
        return;
    }
    let mut differ = |at: String, left: Option<&Value>, right: Option<&Value>| {
        into.push(Difference {
            at,
            reference: show(left),
            candidate: show(right),
        });
    };
    match (reference, candidate) {
        (Value::Object(left), Value::Object(right)) => {
            let mut keys: Vec<&String> = left.keys().chain(right.keys()).collect();
            keys.sort();
            keys.dedup();
            for key in keys {
                let child = format!("{at}/{key}");
                match (left.get(key), right.get(key)) {
                    (Some(a), Some(b)) => compare(&child, a, b, into),
                    (a, b) => into.push(Difference {
                        at: child,
                        reference: show(a),
                        candidate: show(b),
                    }),
                }
            }
        }
        (Value::Array(left), Value::Array(right)) => {
            for index in 0..left.len().max(right.len()) {
                let child = format!("{at}/{index}");
                match (left.get(index), right.get(index)) {
                    (Some(a), Some(b)) => compare(&child, a, b, into),
                    (a, b) => into.push(Difference {
                        at: child,
                        reference: show(a),
                        candidate: show(b),
                    }),
                }
            }
        }
        (a, b) => differ(at.to_owned(), Some(a), Some(b)),
    }
}

/// A `conversation.queue` or `conversation.toolCall` notice not yet written is replaced by the next
/// one of its conversation or call, on either server, depending on timing. So one side may have
/// fewer: all of them among the other's, in order, and the same last one. The
/// other side is cut to those; anything else stays a difference.
pub fn settle_replaced(reference: &mut Value, candidate: &mut Value) {
    let (Value::Object(reference), Value::Object(candidate)) = (reference, candidate) else {
        return;
    };
    for (key, left) in reference {
        let scope = match key.rsplit(':').next() {
            Some("conversation.queue") => "/event/data/conversationId",
            Some("conversation.toolCall") => "/event/data/toolCall/id",
            _ => continue,
        };
        let (Some(Value::Array(left)), Some(Value::Array(right))) =
            (Some(left), candidate.get_mut(key))
        else {
            continue;
        };
        let scope = |notice: &Value| notice.pointer(scope).cloned();
        let scopes: Vec<Option<Value>> = left.iter().map(scope).collect();
        for id in scopes {
            let of = |notices: &[Value]| -> Vec<usize> {
                (0..notices.len())
                    .filter(|&at| scope(&notices[at]) == id)
                    .collect()
            };
            let (a, b) = (of(left), of(right));
            if a.len() > b.len() {
                cut(left, &a, right, &b);
            } else if b.len() > a.len() {
                cut(right, &b, left, &a);
            }
        }
    }
}

/// Removes from `long` what `short` skipped, if it only skipped.
fn cut(long: &mut Vec<Value>, of_long: &[usize], short: &[Value], of_short: &[usize]) {
    let (Some(&last), Some(&newest)) = (of_long.last(), of_short.last()) else {
        return;
    };
    if long[last] != short[newest] {
        return;
    }
    let mut wanted = of_short.iter().map(|&at| &short[at]).peekable();
    let skipped: Vec<usize> = of_long
        .iter()
        .copied()
        .filter(|&at| wanted.next_if_eq(&&long[at]).is_none())
        .collect();
    if wanted.next().is_none() {
        for at in skipped.into_iter().rev() {
            long.remove(at);
        }
    }
}

/// Removes approved differences and returns the approvals that matched nothing.
pub fn approve<'a>(
    differences: &mut Vec<Difference>,
    approvals: &'a [Approval],
) -> Vec<&'a Approval> {
    let mut used = vec![false; approvals.len()];
    differences.retain(|difference| {
        let mut approved = false;
        for (number, approval) in approvals.iter().enumerate() {
            if selects(&approval.at, &difference.at) {
                used[number] = true;
                approved = true;
            }
        }
        !approved
    });
    approvals
        .iter()
        .zip(used)
        .filter_map(|(approval, used)| (!used).then_some(approval))
        .collect()
}

/// Two long texts cut to the region around their first difference.
pub fn excerpt(reference: &str, candidate: &str) -> (usize, String, String) {
    let first = reference
        .bytes()
        .zip(candidate.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(reference.len().min(candidate.len()));
    let cut = |text: &str| {
        let mut start = first.saturating_sub(120).min(text.len());
        while !text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (first + 280).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        let before = if start > 0 { "…" } else { "" };
        let after = if end < text.len() { "…" } else { "" };
        format!("{before}{}{after}", &text[start..end])
    };
    (first, cut(reference), cut(candidate))
}

#[cfg(test)]
#[path = "tests/diff.rs"]
mod tests;
