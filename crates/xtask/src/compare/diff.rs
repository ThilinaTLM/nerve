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
