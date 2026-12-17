use super::*;
fn u(s: &str) -> Text {
    s.encode_utf16().collect()
}
fn document() -> Document {
    Document {
        id: vec![1],
        kind: vec![2],
        fields: vec![Field::Text {
            key: FieldKey::Name,
            value: u("x"),
            lower: u("x"),
            alignment: None,
        }],
    }
}
#[test]
fn typed_path_maps_expanding_case_offsets_and_preserves_scores() {
    let candidate = Candidate::compact(
        u("src/İ.ts"),
        false,
        PathInput {
            lower: Some(u("src/i\u{307}.ts")),
            ..PathInput::default()
        },
    )
    .unwrap();
    let field = Field::Path {
        candidate,
        alignment: Some(Box::new(Alignment {
            value: u("src/İİ.ts"),
            spans: vec![[4, 4, 1, 2]],
            cached_path: None,
        })),
        source_length: 8,
    };
    let make_query = |text: &str, aligned: Option<&str>| Query {
        value: u(text),
        lower: u(&text.to_lowercase()),
        path: u(&text.to_lowercase()),
        aligned: aligned.map(u),
        folder: false,
        ordered: false,
        terms: vec![Term {
            value: u(text),
            lower: u(&text.to_lowercase()),
            aligned: aligned.map(u),
        }],
    };
    let flag = AtomicBool::new(false);
    assert_eq!(
        field
            .path_match(&make_query("ts", None), &flag)
            .unwrap()
            .unwrap()
            .1,
        vec![[6, 8]]
    );
    assert_eq!(
        field
            .path_match(&make_query("İ.t", Some("İİ.t")), &flag)
            .unwrap()
            .unwrap()
            .1,
        vec![[4, 7]]
    );
    let Field::Path { candidate, .. } = &field else {
        unreachable!()
    };
    assert_eq!(
        field
            .path_match(&make_query("ts", None), &flag)
            .unwrap()
            .unwrap()
            .0,
        rank(candidate, &make_query("ts", None), &flag)
            .unwrap()
            .unwrap()
            .0
    );
    assert_eq!(field.records(), 6); // Field + two original/lower segment views + one sparse span.
    let literal = Field::Path {
        candidate: Candidate::compact(u("src/i\u{307}.ts"), false, PathInput::default()).unwrap(),
        alignment: None,
        source_length: 9,
    };
    assert_eq!(
        literal
            .path_match(&make_query("İ.t", Some("İİ.t")), &flag)
            .unwrap()
            .unwrap()
            .1,
        vec![[4, 8]]
    );
}
#[test]
fn native_structure_bounds_reject_before_publication_and_discard_resets_staging() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    let mut empty = document();
    empty.fields.clear();
    assert!(engine.stage(vec![empty], vec![], &flag).is_err());
    engine.staged_fields = MAX_FIELDS;
    assert!(engine.stage(vec![document()], vec![], &flag).is_err());
    engine.discard();
    engine.staged_records = MAX_RECORDS;
    assert!(engine.stage(vec![document()], vec![], &flag).is_err());
    engine.discard();
    engine.stage(vec![document()], vec![], &flag).unwrap();
    engine.records = MAX_RECORDS;
    assert!(engine.commit(&flag).is_err());
    assert_eq!(engine.revision, 0);
    assert!(engine.documents.is_empty());
    engine.records = 0;
    engine.discard();
    engine.stage(vec![document()], vec![], &flag).unwrap();
    assert_eq!(engine.commit(&flag), Ok(1));
    assert_eq!(engine.fields, 1);
    assert_eq!(engine.records, 2);
}
