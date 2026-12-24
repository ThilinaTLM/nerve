//! Both regular expression engines against Node.

mod common;

use common::golden;
use nerve_compat::regex::Regex;
use nerve_compat::utf16;
use serde_json::Value;

type Case = (String, String, String, usize, Value);

fn cases() -> Vec<Case> {
    let mut cases: Vec<Case> = golden(include_str!("golden/regex.golden"));
    // V8 can report an empty match inside a surrogate pair; neither engine does.
    cases.retain(|(_, _, text, _, expected)| {
        let index = expected.get(0).and_then(Value::as_u64);
        !index.is_some_and(|index| inside_pair(text, index as usize))
    });
    cases
}

fn inside_pair(text: &str, index: usize) -> bool {
    utf16::unit_offset(text, utf16::byte_offset(text, index)) != index
}

fn expected_groups(found: &[Value]) -> (usize, Vec<Option<String>>) {
    let index = found[0].as_u64().expect("index") as usize;
    let groups = found[1..]
        .iter()
        .map(|g| g.as_str().map(str::to_owned))
        .collect();
    (index, groups)
}

/// The trusted engine, for the cases without `g` and `y`, which only move the start.
#[test]
fn regress_matches_node() {
    let mut failures = Vec::new();
    for (source, flags, text, _, expected) in cases() {
        // `regress` also accepts some patterns that JavaScript rejects.
        if flags.contains(['g', 'y']) || expected == Value::Bool(false) {
            continue;
        }
        let actual = Regex::with_flags(&source, flags.as_str()).map(|re| {
            re.find(&text).map(|m| {
                let groups = std::iter::once(Some(m.range()))
                    .chain(m.captures.iter().cloned())
                    .map(|r| r.map(|r| text[r].to_owned()))
                    .collect();
                (utf16::unit_offset(&text, m.start()), groups)
            })
        });
        let same = match (&actual, &expected) {
            (Ok(None), Value::Null) => true,
            (Ok(Some(actual)), Value::Array(found)) => *actual == expected_groups(found),
            _ => false,
        };
        // Outside Unicode mode JavaScript matches half a pair, which a byte engine cannot.
        let astral = !flags.contains(['u', 'v'])
            && [&source, &text]
                .iter()
                .any(|s| s.chars().any(|c| c.len_utf16() == 2));
        // `regress` reads `\u{61}` as a code point also without the flag `u`.
        let braces = !flags.contains(['u', 'v']) && source.contains("\\u{");
        if !same && !astral && !braces {
            failures.push(format!(
                "/{source}/{flags} on {text:?}: {actual:?} != {expected}"
            ));
        }
    }
    common::assert_none(failures);
}

#[cfg(feature = "bounded-regex")]
mod bounded {
    use std::time::{Duration, Instant};

    use nerve_compat::regex::{BoundedRegex, RegexError};

    use super::*;

    const LIMIT: Duration = Duration::from_secs(5);

    #[test]
    fn matches_node() {
        let mut failures = Vec::new();
        for (source, flags, text, from, expected) in cases() {
            let actual = BoundedRegex::new(&source, &flags, LIMIT)
                .and_then(|re| re.captures_at(&text, from));
            let same = match (&actual, &expected) {
                (Err(RegexError::Syntax(_)), Value::Bool(false)) | (Ok(None), Value::Null) => true,
                (Ok(Some(c)), Value::Array(found)) => {
                    (c.index, c.groups.clone()) == expected_groups(found)
                }
                _ => false,
            };
            if !same {
                failures.push(format!(
                    "/{source}/{flags} on {text:?} from {from}: {actual:?} != {expected}"
                ));
            }
        }
        common::assert_none(failures);
    }

    #[test]
    fn a_runaway_pattern_stops() {
        let limit = Duration::from_millis(200);
        let regex = BoundedRegex::new("(a+)+$", "", limit).expect("pattern");
        let start = Instant::now();
        let text = format!("{}!", "a".repeat(64));
        assert_eq!(regex.is_match(&text), Err(RegexError::Timeout));
        assert!(start.elapsed() < Duration::from_secs(3));
        // The engine stays usable.
        assert_eq!(regex.is_match("aaa"), Ok(true));
    }

    #[test]
    fn works_across_threads() {
        let regex = BoundedRegex::new("(?<=port )(\\d+)", "i", LIMIT).expect("pattern");
        let found = std::thread::spawn(move || regex.captures("Port 8080").expect("match"));
        let found = found.join().expect("thread").expect("some");
        assert_eq!((found.index, found.end), (5, 9));
        assert_eq!(found.groups[1].as_deref(), Some("8080"));
    }

    #[test]
    fn reports_syntax_errors() {
        let error = BoundedRegex::new("(", "", LIMIT).expect_err("invalid");
        assert!(matches!(error, RegexError::Syntax(m) if m.starts_with("SyntaxError: ")));
    }
}
