use super::*;
fn u(value: &str) -> Text {
    value.encode_utf16().collect()
}
fn path() -> Field {
    Field::Path {
        candidate: Candidate::compact(
            u("src/İ.ts"),
            false,
            PathInput {
                lower: Some(u("src/i\u{307}.ts")),
                ..PathInput::default()
            },
        )
        .unwrap(),
        alignment: Some(Box::new(Alignment {
            value: u("src/İİ.ts"),
            spans: vec![[4, 4, 1, 2]],
            cached_path: None,
        })),
        source_length: 8,
    }
}
fn q() -> Query {
    Query {
        value: u("ts"),
        lower: u("ts"),
        path: u("ts"),
        aligned: None,
        folder: false,
        ordered: false,
        terms: vec![Term {
            value: u("ts"),
            lower: u("ts"),
            aligned: None,
        }],
    }
}
#[test]
fn sparse_cache_reuses_the_same_matcher_and_is_optional_under_record_pressure() {
    let flag = AtomicBool::new(false);
    let mut field = path();
    let uncached = field.path_match(&q(), &flag).unwrap();
    assert_eq!(field.prepare_cache(0), 0);
    assert_eq!(field.prepare_cache(5), 5);
    assert_eq!(field.cache_records(), 5);
    assert_eq!(field.path_match(&q(), &flag).unwrap(), uncached);
    let mut engine = Engine::default();
    engine
        .stage(
            vec![Document {
                id: vec![1],
                kind: vec![2],
                fields: vec![path()],
            }],
            vec![],
            &flag,
        )
        .unwrap();
    engine.commit(&flag).unwrap();
    assert_eq!(engine.cache_records, 5);
    // Abstract full-budget boundary without allocating millions of records.
    engine.records = MAX_RECORDS - 5;
    engine
        .stage(
            vec![Document {
                id: vec![3],
                kind: vec![2],
                fields: vec![Field::Text {
                    key: FieldKey::Name,
                    value: u("x"),
                    lower: u("x"),
                    alignment: None,
                }],
            }],
            vec![],
            &flag,
        )
        .unwrap();
    assert_eq!(engine.commit(&flag), Ok(2)); // Optional cache eviction must not reject the update.
    assert_eq!(engine.cache_records, 0);
    assert!(engine.records + engine.cache_records <= MAX_RECORDS);
    assert_eq!(
        engine.query(&q(), None, None, 64, &flag).unwrap().items[0].matches[0].ranges,
        vec![[6, 8]]
    );
}
#[test]
fn range_mapping_reuses_its_buffer_and_matches_the_previous_canonical_union() {
    let field = path();
    let mut random = 7u32;
    for count in 0..128 {
        let mut ranges = Vec::with_capacity(128);
        for _ in 0..count {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            let start = random % 40;
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            ranges.push([start, random % 40]);
        }
        let mut expected: Vec<[u32; 2]> = ranges
            .iter()
            .filter_map(|r| {
                let mut mapped = *r;
                if let Field::Path {
                    alignment: Some(alignment),
                    ..
                } = &field
                {
                    alignment.map_range(&mut mapped);
                }
                mapped[0] = mapped[0].min(8);
                mapped[1] = mapped[1].min(8);
                (mapped[0] < mapped[1]).then_some(mapped)
            })
            .collect();
        expected.sort();
        let mut reference: Vec<[u32; 2]> = vec![];
        for range in expected {
            if let Some(last) = reference.last_mut()
                && range[0] <= last[1]
            {
                last[1] = last[1].max(range[1]);
                continue;
            }
            reference.push(range);
        }
        let pointer = ranges.as_ptr();
        field.remap_ranges(&mut ranges);
        assert_eq!(ranges, reference);
        assert_eq!(ranges.as_ptr(), pointer);
    }
}
