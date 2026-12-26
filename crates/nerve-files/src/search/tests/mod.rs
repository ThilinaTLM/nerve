use super::*;
fn u(s: &str) -> Text {
    s.encode_utf16().collect()
}
fn term(s: &str) -> Term {
    Term {
        aligned: None,
        value: u(s),
        lower: u(&s.to_lowercase()),
    }
}
fn candidate(path: &str) -> Candidate {
    let segments: Vec<Text> = path.split('/').map(u).collect();
    let name = segments.last().unwrap().clone();
    Candidate {
        path: u(path),
        path_lower: u(&path.to_lowercase()),
        name: name.clone(),
        name_lower: name.clone(),
        stem: name.clone(),
        stem_lower: name,
        segments_lower: segments.clone(),
        depth: segments.len() as u32,
        segments,
        directory: false,
    }
}
fn q(s: &str) -> Query {
    Query {
        aligned: None,
        value: u(s),
        lower: u(&s.to_lowercase()),
        path: u(s.trim_end_matches('/')),
        folder: s.ends_with('/'),
        ordered: s.contains('/'),
        terms: s
            .trim_end_matches('/')
            .split(if s.contains('/') { '/' } else { ' ' })
            .filter(|s| !s.is_empty())
            .map(term)
            .collect(),
    }
}
#[test]
fn scores_and_utf16_offsets() {
    let c = candidate("😀/hello");
    let closed = AtomicBool::new(false);
    assert_eq!(
        rank(&c, &q("hello"), &closed).unwrap().unwrap(),
        (18178., vec![[3, 8]])
    );
    assert_eq!(
        rank(&c, &q("😀/he"), &closed).unwrap().unwrap(),
        (16047.6, vec![[0, 5]])
    );
}
#[test]
fn ordered_and_distinct_unordered_terms() {
    let closed = AtomicBool::new(false);
    assert!(
        rank(&candidate("src/file"), &q("sr/fi"), &closed)
            .unwrap()
            .is_some()
    );
    assert!(
        rank(&candidate("file/src"), &q("sr/fi"), &closed)
            .unwrap()
            .is_none()
    );
    for path in ["src/file", "file/src"] {
        assert!(
            rank(&candidate(path), &q("sr fi"), &closed)
                .unwrap()
                .is_some()
        );
    }
    assert!(
        rank(&candidate("src"), &q("s s"), &closed)
            .unwrap()
            .is_none()
    );
}
#[test]
fn fuzzy_cancellation_and_code_units() {
    let closed = AtomicBool::new(false);
    let m = text(&term("fb"), &u("fooBar"), &u("foobar"), &closed)
        .unwrap()
        .unwrap();
    assert_eq!(m.ranges, vec![[0, 1], [3, 4]]);
    assert!(
        text(
            &term("fb"),
            &u("fooBar"),
            &u("foobar"),
            &AtomicBool::new(true)
        )
        .is_err()
    );
    let t = Term {
        aligned: None,
        value: vec![0xd800].into(),
        lower: vec![0xd800].into(),
    };
    assert_eq!(
        text(&t, &[0xd800], &[0xd800], &closed)
            .unwrap()
            .unwrap()
            .ranges,
        vec![[0, 1]]
    );
}
