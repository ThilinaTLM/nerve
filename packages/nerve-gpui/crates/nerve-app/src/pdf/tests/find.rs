use super::*;
use crate::pdf::text::{RawGlyph, layout};
use nerve_ui::search::{SearchOptions, compile};

fn page(lines: &[&str]) -> PageText {
    let mut glyphs = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let y = 20.0 + row as f32 * 14.0;
        for (i, c) in line.chars().enumerate() {
            let x = i as f32 * 5.0;
            if c != ' ' {
                glyphs.push(RawGlyph {
                    text: c.to_string(),
                    quad: [
                        (x, y + 2.2),
                        (x + 5.0, y + 2.2),
                        (x + 5.0, y - 8.8),
                        (x, y - 8.8),
                    ],
                    dir: (1.0, 0.0),
                    size: 10.0,
                });
            }
        }
    }
    layout(&glyphs)
}

fn find(text: &PageText, query: &str, options: SearchOptions) -> Vec<String> {
    let re = compile(query, options).unwrap();
    page_matches(0, text, &re, MAX_MATCHES)
        .into_iter()
        .map(|m| text.slice(m.chars).to_string())
        .collect()
}

#[test]
fn matches_across_line_wraps_and_hyphenation() {
    let text = page(&["a dynamic com-", "piler for", "Java-", "Script here"]);
    let plain = SearchOptions::default();
    assert_eq!(find(&text, "compiler", plain), ["com-\npiler"]);
    assert_eq!(find(&text, "piler for java", plain), ["piler for\nJava"]);
    // Before an uppercase letter the hyphen is real.
    assert_eq!(find(&text, "java-script", plain), ["Java-\nScript"]);
}

#[test]
fn uses_the_editor_options() {
    let text = page(&["Find the finder, find"]);
    let case = SearchOptions {
        match_case: true,
        ..Default::default()
    };
    let word = SearchOptions {
        whole_word: true,
        ..Default::default()
    };
    let regex = SearchOptions {
        regex: true,
        ..Default::default()
    };
    assert_eq!(find(&text, "find", SearchOptions::default()).len(), 3);
    assert_eq!(find(&text, "find", case), ["find", "find"]);
    assert_eq!(find(&text, "find", word), ["Find", "find"]);
    assert_eq!(find(&text, r"\w+der", regex), ["finder"]);
}

#[test]
fn match_rects_cover_each_line() {
    let text = page(&["one com-", "piler"]);
    let re = compile("compiler", SearchOptions::default()).unwrap();
    let found = page_matches(3, &text, &re, 10);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].page, 3);
    assert_eq!(found[0].rects.len(), 2);
}

fn m(page: usize) -> Match {
    Match {
        page,
        chars: 0..1,
        rects: Vec::new(),
    }
}

#[test]
fn steps_wrap_and_start_from_the_current_page() {
    let matches = [m(1), m(4), m(4), m(9)];
    assert_eq!(step(&matches, None, true, 3), Some(1));
    assert_eq!(step(&matches, None, true, 10), Some(0));
    assert_eq!(step(&matches, None, false, 3), Some(0));
    assert_eq!(step(&matches, None, false, 0), Some(3));
    assert_eq!(step(&matches, Some(3), true, 0), Some(0));
    assert_eq!(step(&matches, Some(0), false, 0), Some(3));
    assert_eq!(step(&[], None, true, 0), None);
}

#[test]
fn readout_states() {
    assert_eq!(readout(false, false, 0, None, 0, 10), "");
    assert_eq!(readout(true, true, 0, None, 0, 10), "Invalid");
    assert_eq!(readout(true, false, 0, None, 4, 10), "Page 5/10");
    assert_eq!(readout(true, false, 3, Some(0), 4, 10), "1 of 3+");
    assert_eq!(readout(true, false, 0, None, 10, 10), "No results");
    assert_eq!(readout(true, false, 27, Some(2), 10, 10), "3 of 27");
    assert_eq!(
        readout(true, false, MAX_MATCHES, Some(0), 3, 10),
        "1 of 20000+"
    );
}
