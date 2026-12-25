//! Zod's checks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nerve_compat::regex::Regex;
use serde_json::{Value, json};

use super::{Issue, Refine, Rule};

/// `z.iso.datetime()`.
const DATETIME: &str = r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z))$";

const MAX_SAFE: f64 = 9_007_199_254_740_991.0;

/// Runs the checks of one value after its type was read.
pub(super) fn apply(rules: &[Rule], value: &mut Value, issues: &mut Vec<Issue>) {
    // Sizes are checked even after a wrong type, when the value has a length.
    let aborted = issues.iter().any(|issue| !issue.continues);
    let mut failed = aborted;
    for rule in rules {
        match *rule {
            Rule::MinLen(min) => size(value, issues, Some(min), None, false),
            Rule::MaxLen(max) => size(value, issues, None, Some(max), false),
            Rule::ExactLen(len) => size(value, issues, Some(len), Some(len), true),
            _ if failed => continue,
            Rule::Trim => {
                if let Value::String(text) = value {
                    let trimmed = nerve_compat::text::trim(text);
                    if trimmed.len() != text.len() {
                        *text = trimmed.to_owned();
                    }
                }
            }
            Rule::Int => int(value, issues),
            Rule::Min(bound) => range(value, issues, bound, true, true),
            Rule::Gt(bound) => range(value, issues, bound, false, true),
            Rule::Max(bound) => range(value, issues, bound, true, false),
            Rule::Lt(bound) => range(value, issues, bound, false, false),
            Rule::Regex(pattern) => format(value, issues, "regex", pattern, None),
            Rule::RegexMessage(pattern, message) => {
                format(value, issues, "regex", pattern, Some(message));
            }
            Rule::Datetime => format(value, issues, "datetime", DATETIME, None),
            Rule::StartsWith(prefix) => {
                if let Value::String(text) = value
                    && !text.starts_with(prefix)
                {
                    let detail = json!({
                        "origin": "string", "code": "invalid_format",
                        "format": "starts_with", "prefix": prefix,
                    });
                    let message = format!("Invalid string: must start with \"{prefix}\"");
                    issues.push(Issue::new(detail, message).continuing());
                }
            }
            Rule::Url => url(value, issues),
            // `z.union([publicUrlSchema, z.literal("")])`.
            Rule::UrlOrEmpty if value.as_str() == Some("") => {}
            Rule::UrlOrEmpty => url(value, issues),
            Rule::Check(check) => check(value, &mut Refine(issues)),
            // Applied by the walk, per item.
            Rule::Each(_) | Rule::Keys(_) | Rule::Coerce | Rule::Preprocess(_) => {}
        }
        failed = issues.iter().any(|issue| !issue.continues);
    }
}

fn size(value: &Value, issues: &mut Vec<Issue>, min: Option<u64>, max: Option<u64>, exact: bool) {
    let (origin, unit, length) = match value {
        Value::String(text) => {
            let units = nerve_compat::utf16::len(text) as u64;
            // Code points decide only where UTF-16 units could mislead.
            let in_doubt = min.is_some_and(|min| units >= min && (exact || units < min * 2))
                || max.is_some_and(|max| units > max && units <= max * 2);
            let length = if in_doubt {
                nerve_compat::utf16::code_point_len(text) as u64
            } else {
                units
            };
            ("string", "characters", length)
        }
        Value::Array(items) => ("array", "items", items.len() as u64),
        _ => return,
    };
    let (code, word, limit, key, sign) = match (min, max) {
        (Some(min), _) if length < min => ("too_small", "Too small", min, "minimum", ">="),
        (_, Some(max)) if length > max => ("too_big", "Too big", max, "maximum", "<="),
        _ => return,
    };
    let mut detail = json!({ "origin": origin, "code": code, key: limit, "inclusive": true });
    let sign = if exact {
        detail["exact"] = Value::Bool(true);
        "exactly "
    } else {
        sign
    };
    let message = format!("{word}: expected {origin} to have {sign}{limit} {unit}");
    issues.push(Issue::new(detail, message).continuing());
}

fn int(value: &mut Value, issues: &mut Vec<Issue>) {
    let Some(number) = value.as_f64() else { return };
    if number.fract() != 0.0 {
        let detail = json!({ "expected": "int", "format": "safeint", "code": "invalid_type" });
        issues.push(Issue::new(
            detail,
            "Invalid input: expected int, received number",
        ));
        return;
    }
    if number.abs() > MAX_SAFE {
        let (code, key, limit, word, sign) = if number > 0.0 {
            (
                "too_big",
                "maximum",
                9_007_199_254_740_991_i64,
                "Too big",
                "<=",
            )
        } else {
            (
                "too_small",
                "minimum",
                -9_007_199_254_740_991_i64,
                "Too small",
                ">=",
            )
        };
        let detail = json!({
            "code": code, key: limit,
            "note": "Integers must be within the safe integer range.",
            "origin": "int", "inclusive": true,
        });
        let message = format!("{word}: expected int to be {sign}{limit}");
        issues.push(Issue::new(detail, message).continuing());
    }
}

fn range(value: &Value, issues: &mut Vec<Issue>, bound: f64, inclusive: bool, lower: bool) {
    let Some(number) = value.as_f64() else { return };
    let holds = match (lower, inclusive) {
        (true, true) => number >= bound,
        (true, false) => number > bound,
        (false, true) => number <= bound,
        (false, false) => number < bound,
    };
    if holds {
        return;
    }
    let (code, key, word, sign) = if lower {
        ("too_small", "minimum", "Too small", ">")
    } else {
        ("too_big", "maximum", "Too big", "<")
    };
    let limit = number_value(bound);
    let detail = json!({ "origin": "number", "code": code, key: limit, "inclusive": inclusive });
    let equals = if inclusive { "=" } else { "" };
    let message = format!(
        "{word}: expected number to be {sign}{equals}{}",
        nerve_compat::number::to_js_string(bound)
    );
    issues.push(Issue::new(detail, message).continuing());
}

pub(super) fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE {
        json!(number as i64)
    } else {
        json!(number)
    }
}

/// Whether `text` matches a pattern of this repository, compiled once a thread.
pub(crate) fn matches(pattern: &'static str, text: &str) -> bool {
    thread_local! {
        static COMPILED: RefCell<HashMap<&'static str, Option<Rc<Regex>>>> =
            RefCell::default();
    }
    let regex = COMPILED.with_borrow_mut(|compiled| {
        compiled
            .entry(pattern)
            .or_insert_with(|| Regex::new(pattern).ok().map(Rc::new))
            .clone()
    });
    regex.is_some_and(|regex| regex.find(text).is_some())
}

fn format(
    value: &Value,
    issues: &mut Vec<Issue>,
    name: &str,
    pattern: &'static str,
    custom: Option<&str>,
) {
    let Value::String(text) = value else { return };
    // Patterns are written in this repository.
    if matches(pattern, text) {
        return;
    }
    let shown = format!("/{pattern}/");
    let message = if let Some(custom) = custom {
        custom.to_owned()
    } else if name == "regex" {
        format!("Invalid string: must match pattern {shown}")
    } else {
        "Invalid ISO datetime".to_owned()
    };
    let detail = json!({
        "origin": "string", "code": "invalid_format", "format": name, "pattern": shown,
    });
    issues.push(Issue::new(detail, message).continuing());
}

/// `new URL(text.trim())`; the parsed input replaces the value.
fn url(value: &mut Value, issues: &mut Vec<Issue>) {
    let Value::String(text) = value else { return };
    let trimmed = nerve_compat::text::trim(text);
    if ::url::Url::parse(trimmed).is_ok() {
        *text = trimmed.replace(['\t', '\n', '\r'], "");
    } else {
        let detail = json!({ "code": "invalid_format", "format": "url" });
        issues.push(Issue::new(detail, "Invalid URL").continuing());
    }
}
