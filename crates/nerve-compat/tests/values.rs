//! Numbers, JSON and dates against Node.

mod common;

use common::{assert_none, golden};
use nerve_compat::{date, json, number};
use serde::{Deserialize, Serialize};

fn double(text: &str) -> f64 {
    text.parse().expect("double")
}

/// Distinguishes -0 and treats NaN as equal to itself.
fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
}

#[derive(Deserialize)]
struct Numbers {
    format: Vec<(String, String, u8, String, String)>,
    parse: Vec<(String, String)>,
    bytes: Vec<(u64, String)>,
}

#[test]
fn numbers() {
    let cases: Numbers = golden(include_str!("golden/number.golden"));
    let mut failures = Vec::new();
    for (value, string, digits, fixed, rounded) in cases.format {
        let n = double(&value);
        let actual = (number::to_js_string(n), number::to_fixed(n, digits));
        if actual != (string, fixed.clone()) || !same(number::math_round(n), double(&rounded)) {
            failures.push(format!("{value} ({digits}): {actual:?} {fixed} {rounded}"));
        }
    }
    for (input, expected) in cases.parse {
        let actual = number::parse_number(&input);
        if !same(actual, double(&expected)) {
            failures.push(format!("Number({input:?}): {actual} != {expected}"));
        }
    }
    for (bytes, expected) in cases.bytes {
        let actual = number::format_byte_size(bytes);
        if actual != expected {
            failures.push(format!("{bytes}: {actual} != {expected}"));
        }
    }
    assert_none(failures);
}

#[test]
fn parse_and_stringify() {
    type Case = (String, String, String, String, String);
    let cases: Vec<Case> = golden(include_str!("golden/json.golden"));
    let mut failures = Vec::new();
    for (text, compact, pretty, by_locale, by_units) in cases {
        let Ok(value) = json::parse(&text) else {
            failures.push(format!("rejected {text:?}"));
            continue;
        };
        let actual = [
            json::stringify_value(&value),
            json::stringify_pretty(&value).expect("value"),
            json::canonical_by_locale(&value),
            json::canonical_by_code_units(&value),
        ];
        let expected = [compact, pretty, by_locale, by_units];
        for (actual, expected) in actual.iter().zip(&expected) {
            if actual != expected {
                failures.push(format!("{text:?}: {actual} != {expected}"));
            }
        }
    }
    assert_none(failures);
}

#[test]
fn stringify_keeps_field_order_and_skips_none() {
    #[derive(Serialize)]
    struct Record {
        z: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        missing: Option<u8>,
        a: f32,
        nan: f64,
        big: u64,
    }
    let record = Record {
        z: 1.0,
        missing: None,
        a: 0.5,
        nan: f64::NAN,
        big: u64::MAX,
    };
    assert_eq!(
        json::stringify(&record).expect("record"),
        r#"{"z":1,"a":0.5,"nan":null,"big":18446744073709552000}"#
    );
    assert_eq!(json::quote("a\u{1}\u{2028}"), "\"a\\u0001\u{2028}\"");
}

#[derive(Deserialize)]
struct Dates {
    iso: Vec<(i64, String)>,
    parse: Vec<(String, Option<i64>, bool)>,
}

#[test]
fn dates() {
    let cases: Dates = golden(include_str!("golden/date.golden"));
    let mut failures = Vec::new();
    for (ms, expected) in cases.iso {
        let actual = date::to_iso_string(ms);
        if actual.as_ref() != Some(&expected) {
            failures.push(format!("{ms}: {actual:?} != {expected}"));
        }
    }
    for (text, expected, standard) in cases.parse {
        // The generator runs in UTC.
        let actual = date::parse(&text).map(|parsed| parsed.epoch_ms(0));
        // Only the standard forms must be read; others may give `None`, never another value.
        if actual != expected && (standard || actual.is_some()) {
            failures.push(format!("Date.parse({text:?}): {actual:?} != {expected:?}"));
        }
    }
    assert_none(failures);
    assert_eq!(date::to_iso_string(i64::MAX), None);
    assert_eq!(
        date::parse("2024-01-01T01:00").map(|p| p.epoch_ms(60)),
        Some(1_704_067_200_000)
    );
}
