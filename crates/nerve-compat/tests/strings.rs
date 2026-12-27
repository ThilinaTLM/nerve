//! UTF-16, order, whitespace, case, NFC and UTF-8 decoding against Node.

mod common;

use std::cmp::Ordering;

use common::{assert_none, golden};
use nerve_compat::order::{self, LocaleOptions};
use nerve_compat::{text, utf16};
use serde::Deserialize;

#[test]
fn utf16_lengths_and_slices() {
    type Case = (String, usize, usize, i64, Option<i64>, String);
    let cases: Vec<Case> = golden(include_str!("golden/utf16.golden"));
    let mut failures = Vec::new();
    for (s, length, points, start, end, sliced) in cases {
        let actual = (
            utf16::len(&s),
            utf16::code_point_len(&s),
            utf16::slice(&s, start, end),
        );
        if actual != (length, points, sliced.clone()) {
            failures.push(format!("{s:?} {start} {end:?}: {actual:?} != {sliced:?}"));
        }
    }
    assert_none(failures);
}

#[test]
fn utf16_offsets_and_truncation() {
    let s = "a😀é";
    assert_eq!(utf16::truncate(s, 2), "a");
    assert_eq!(utf16::truncate(s, 3), "a😀");
    assert_eq!(utf16::truncate(s, 9), s);
    assert_eq!(utf16::byte_offset(s, 3), 5);
    assert_eq!(utf16::unit_offset(s, 5), 3);
    assert_eq!(utf16::unit_offset(s, 3), 1);
}

#[derive(Deserialize)]
struct Order {
    pairs: Vec<(String, String, i8, i8, i8, i8, i8)>,
    words: Vec<String>,
    sorted: Vec<String>,
}

fn sign(order: Ordering) -> i8 {
    order as i8
}

#[test]
fn comparisons() {
    let Order {
        pairs,
        mut words,
        sorted,
    } = golden(include_str!("golden/order.golden"));
    let with = |a: &str, b: &str, numeric, base_sensitivity| {
        let options = LocaleOptions {
            numeric,
            base_sensitivity,
        };
        sign(order::locale_compare_with(a, b, options))
    };
    let mut failures = Vec::new();
    for (a, b, units, plain, numeric, base, both) in pairs {
        let actual = [
            sign(order::compare_code_units(&a, &b)),
            sign(order::locale_compare(&a, &b)),
            with(&a, &b, true, false),
            with(&a, &b, false, true),
            with(&a, &b, true, true),
        ];
        let expected = [units, plain, numeric, base, both];
        if actual != expected {
            failures.push(format!("{a:?} {b:?}: {actual:?} != {expected:?}"));
        }
    }
    assert_none(failures);
    words.sort_by(|a, b| order::locale_compare(a, b));
    assert_eq!(words, sorted);
}

type Mapping = Vec<(u32, String)>;

#[derive(Deserialize)]
struct Text {
    whitespace: Vec<u32>,
    lower: Mapping,
    upper: Mapping,
    nfc: Mapping,
    strings: Vec<[String; 7]>,
}

#[test]
fn every_code_point() {
    let expected: Text = golden(include_str!("golden/text.golden"));
    let all = || (0..=0x10ffff).filter_map(char::from_u32);
    let whitespace: Vec<u32> = all()
        .filter(|&c| text::is_whitespace(c))
        .map(u32::from)
        .collect();
    assert_eq!(whitespace, expected.whitespace);
    let mut failures = Vec::new();
    let mut check = |name: &str, expected: Mapping, map: &dyn Fn(&str) -> String| {
        let actual: Mapping = all()
            .filter_map(|c| {
                let s = c.to_string();
                let mapped = map(&s);
                (mapped != s).then(|| (u32::from(c), mapped))
            })
            .collect();
        let differences = actual
            .iter()
            .filter(|entry| !expected.contains(entry))
            .map(|entry| format!("{name}: only here {entry:x?}"))
            .chain(
                expected
                    .iter()
                    .filter(|entry| !actual.contains(entry))
                    .map(|entry| format!("{name}: only Node {entry:x?}")),
            )
            .collect();
        failures.extend::<Vec<String>>(differences);
    };
    check("lower", expected.lower, &text::to_lower_case);
    check("upper", expected.upper, &text::to_upper_case);
    check("nfc", expected.nfc, &|s| text::nfc(s).into_owned());
    assert_none(failures);
}

#[test]
fn random_strings() {
    let expected: Text = golden(include_str!("golden/text.golden"));
    let mut failures = Vec::new();
    for case in expected.strings {
        let [s, trimmed, start, end, lower, upper, nfc] = &case;
        let actual = [
            s.clone(),
            text::trim(s).to_owned(),
            text::trim_start(s).to_owned(),
            text::trim_end(s).to_owned(),
            text::to_lower_case(s),
            text::to_upper_case(s),
            text::nfc(s).into_owned(),
        ];
        if actual != [s, trimmed, start, end, lower, upper, nfc].map(String::clone) {
            failures.push(format!("{s:?}: {actual:?} != {case:?}"));
        }
    }
    assert_none(failures);
}

#[test]
fn utf8_decoding() {
    type Case = (Vec<Vec<u8>>, String, String, String);
    let cases: Vec<Case> = golden(include_str!("golden/utf8.golden"));
    let stream = |mut decoder: text::Utf8Decoder, chunks: &[Vec<u8>]| {
        let mut out: String = chunks.iter().map(|chunk| decoder.push(chunk)).collect();
        out.push_str(&decoder.finish());
        out
    };
    let mut failures = Vec::new();
    for (chunks, whole, node, web) in cases {
        let actual = (
            text::decode_utf8(&chunks.concat()).into_owned(),
            stream(text::Utf8Decoder::new(), &chunks),
            stream(text::Utf8Decoder::stripping_bom(), &chunks),
        );
        if actual != (whole.clone(), node.clone(), web.clone()) {
            failures.push(format!(
                "{chunks:x?}: {actual:?} != {:?}",
                (whole, node, web)
            ));
        }
    }
    assert_none(failures);
}
