use super::*;
fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}
fn field(key: FieldKey, s: &str) -> Field {
    Field::Text {
        key,
        value: units(s).into(),
        lower: units(&s.to_lowercase()).into(),
        alignment: None,
    }
}
fn doc(id: &str, fields: Vec<Field>) -> Document {
    Document {
        id: units(id),
        kind: units("opaque-kind"),
        fields,
    }
}
fn q(s: &str) -> Query {
    Query {
        aligned: None,
        value: units(s).into(),
        lower: units(&s.to_lowercase()).into(),
        path: units(s).into(),
        folder: false,
        ordered: false,
        terms: s
            .split_whitespace()
            .map(|t| Term {
                aligned: None,
                value: units(t).into(),
                lower: units(&t.to_lowercase()).into(),
            })
            .collect(),
    }
}
#[test]
fn typed_ties_use_shortest_path_then_id_with_a_nonpath_sentinel() {
    let flag = AtomicBool::new(false);
    let path = |value: &str| Field::Path {
        candidate: Candidate::compact(units(value).into(), false, PathInput::default()).unwrap(),
        alignment: None,
        source_length: value.len(),
    };
    let mut engine = Engine::default();
    engine
        .stage(
            vec![
                doc("a:long", vec![path("long-directory/Composer.ts")]),
                doc(
                    "x:multi",
                    vec![path("long-directory/Composer.ts"), path("x")],
                ),
                doc("z:short", vec![path("q/Composer.ts")]),
                doc("b:short", vec![path("p/Composer.ts")]),
                doc("0:text", vec![field(FieldKey::Name, "Composer.ts")]),
            ],
            vec![],
            &flag,
        )
        .unwrap();
    engine.commit(&flag).unwrap();
    let result = engine
        .query(&q("Composer.ts"), None, None, 64, &flag)
        .unwrap();
    let path_items: Vec<_> = result
        .items
        .iter()
        .filter(|item| item.id != units("0:text"))
        .collect();
    assert_eq!(
        path_items
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
        vec![
            units("x:multi"),
            units("b:short"),
            units("z:short"),
            units("a:long")
        ]
    );
    assert!(
        path_items
            .windows(2)
            .all(|pair| pair[0].lexical_score == pair[1].lexical_score)
    );
    let empty = engine.query(&q(""), None, None, 64, &flag).unwrap();
    assert_eq!(
        empty
            .items
            .iter()
            .map(|item| item.id.clone())
            .collect::<Vec<_>>(),
        vec![
            units("x:multi"),
            units("b:short"),
            units("z:short"),
            units("a:long"),
            units("0:text")
        ]
    );
}
#[test]
fn filtered_queries_deduplicate_ids_and_keep_match_kind_revision_and_limit_semantics() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    engine
        .stage(
            vec![
                doc("a", vec![field(FieldKey::Name, "target")]),
                doc("z", vec![field(FieldKey::Name, "other")]),
            ],
            vec![],
            &flag,
        )
        .unwrap();
    engine.commit(&flag).unwrap();
    let ids = vec![units("z"), units("missing"), units("a"), units("a")];
    let result = engine
        .query(&q("target"), None, Some(&ids), 64, &flag)
        .unwrap();
    assert_eq!(result.revision, 1);
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].id, units("a"));
    assert!(
        engine
            .query(&q("target"), Some(&[]), Some(&ids), 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
    assert!(
        engine
            .query(&q("target"), None, Some(&[]), 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        engine
            .query(&q(""), None, Some(&ids), 1, &flag)
            .unwrap()
            .items
            .len(),
        1
    );
    assert!(
        engine
            .query(&q(""), None, Some(&vec![units("a"); 257]), 64, &flag)
            .is_err()
    );
}
#[test]
fn complete_query_must_cover_identifier_and_title_not_just_one_strong_hit() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    engine
        .stage(
            vec![
                doc(
                    "pr:full",
                    vec![
                        field(FieldKey::Identifier, "271"),
                        field(FieldKey::Title, "fix memory leak"),
                    ],
                ),
                doc(
                    "pr:partial-number",
                    vec![field(FieldKey::Identifier, "271")],
                ),
                doc("pr:partial-title", vec![field(FieldKey::Title, "fix")]),
            ],
            vec![],
            &flag,
        )
        .unwrap();
    assert!(
        engine
            .query(&q(""), None, None, 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(engine.commit(&flag), Ok(1));
    let result = engine.query(&q("271 fix"), None, None, 64, &flag).unwrap();
    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].id, units("pr:full"));
    assert_eq!(result.items[0].matches[0].ranges, vec![[0, 3]]);
    assert_eq!(result.items[0].matches[1].ranges, vec![[0, 3]]);
    assert_eq!(
        result.items[0].matches.iter().map(|m| m.score).sum::<f64>(),
        result.items[0].lexical_score
    );
}
#[test]
fn updates_replace_whole_documents_and_failed_commits_publish_nothing() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    engine
        .stage(
            vec![doc("x:1", vec![field(FieldKey::Name, "old")])],
            vec![],
            &flag,
        )
        .unwrap();
    engine.commit(&flag).unwrap();
    engine
        .stage(
            vec![
                doc("x:1", vec![field(FieldKey::Name, "new")]),
                doc("x:1", vec![field(FieldKey::Name, "duplicate")]),
            ],
            vec![],
            &flag,
        )
        .unwrap();
    assert!(engine.commit(&flag).is_err());
    assert_eq!(
        engine
            .query(&q("old"), None, None, 64, &flag)
            .unwrap()
            .revision,
        1
    );
    assert_eq!(
        engine
            .query(&q("old"), None, None, 64, &flag)
            .unwrap()
            .items
            .len(),
        1
    );
    engine.discard();
    engine
        .stage(
            vec![doc("x:1", vec![field(FieldKey::Title, "new")])],
            vec![],
            &flag,
        )
        .unwrap();
    assert_eq!(engine.commit(&flag), Ok(2));
    assert!(
        engine
            .query(&q("old"), None, None, 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        engine
            .query(&q("new"), None, None, 64, &flag)
            .unwrap()
            .items[0]
            .matches[0]
            .field_index,
        0
    );
    engine
        .stage(
            vec![],
            vec![units("x:1"), units("x:1"), units("missing")],
            &flag,
        )
        .unwrap();
    assert_eq!(engine.commit(&flag), Ok(3));
    engine.stage(vec![], vec![units("x:1")], &flag).unwrap();
    assert_eq!(engine.commit(&flag), Ok(3));
    assert!(
        engine
            .query(&q(""), None, None, 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
}
#[test]
fn weights_ties_filters_and_candidate_pool_are_deterministic() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    let mut documents: Vec<_> = (0..100)
        .rev()
        .map(|i| {
            doc(
                &format!("opaque:{i:03}"),
                vec![field(FieldKey::Name, "same")],
            )
        })
        .collect();
    documents.push(doc("title:x", vec![field(FieldKey::Title, "same")]));
    documents.push(doc(
        "description:x",
        vec![field(FieldKey::Description, "same")],
    ));
    engine.stage(documents, vec![], &flag).unwrap();
    engine.commit(&flag).unwrap();
    let result = engine.query(&q("same"), None, None, 64, &flag).unwrap();
    assert_eq!(result.items.len(), 64);
    assert_eq!(result.items[0].id, units("opaque:000"));
    assert_eq!(result.items[63].id, units("opaque:063"));
    let all = engine.query(&q("same"), None, None, 256, &flag).unwrap();
    assert!(all.items[99].lexical_score > all.items[100].lexical_score);
    assert!(all.items[100].lexical_score > all.items[101].lexical_score);
    assert!(
        engine
            .query(&q("same"), Some(&[]), None, 64, &flag)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        engine
            .query(&q("same"), Some(&[units("opaque-kind")]), None, 64, &flag)
            .unwrap()
            .items
            .len(),
        64
    );
}
#[test]
fn cancelled_commit_and_revision_overflow_never_publish_staged_replacements() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    engine
        .stage(
            vec![doc("x:1", vec![field(FieldKey::Name, "new")])],
            vec![],
            &flag,
        )
        .unwrap();
    assert!(engine.commit(&AtomicBool::new(true)).is_err());
    assert_eq!(engine.revision, 0);
    assert!(engine.documents.is_empty());
    engine.revision = u32::MAX;
    assert!(engine.commit(&flag).is_err());
    assert!(engine.documents.is_empty());
    engine.discard();
    engine.staged_units = MAX_SOURCE_UNITS;
    assert!(
        engine
            .stage(
                vec![doc("x:1", vec![field(FieldKey::Name, "duplicate")])],
                vec![],
                &flag
            )
            .is_err()
    );
}
