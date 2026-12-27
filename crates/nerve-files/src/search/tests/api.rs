use super::*;

fn document(id: &str, fields: &[(&str, &str)]) -> SearchDocument {
    SearchDocument {
        id: id.to_string(),
        kind: "opaque".to_string(),
        fields: fields
            .iter()
            .map(|(key, text)| SearchField {
                key: key.to_string(),
                text: text.to_string(),
            })
            .collect(),
    }
}

fn upsert(documents: Vec<SearchDocument>) -> SearchUpdate {
    SearchUpdate {
        upsert: documents,
        remove: Vec::new(),
    }
}

fn text(value: &str) -> SearchQuery {
    SearchQuery {
        text: value.to_string(),
        ..SearchQuery::default()
    }
}

#[tokio::test]
async fn every_term_must_match_and_ranges_are_utf16() {
    let index = SearchIndex::new();
    let revision = index
        .update(upsert(vec![
            document(
                "pr:271",
                &[("identifier", "271"), ("title", "fix memory leak")],
            ),
            document("partial", &[("identifier", "271")]),
            document("path", &[("path", "src/\u{130}x/\u{1F600}Fix.ts")]),
        ]))
        .await
        .expect("update");
    assert_eq!(revision, 1);
    let result = index.query(text("271 fix")).await.expect("query");
    let ids: Vec<&str> = result.items.iter().map(|item| item.id.as_str()).collect();
    assert_eq!(ids, ["pr:271"]);
    let ranges: Vec<_> = result.items[0]
        .matches
        .iter()
        .map(|found| (found.field_index, found.ranges.clone()))
        .collect();
    assert_eq!(ranges, [(0, vec![[0, 3]]), (1, vec![[0, 3]])]);
    // The dotted capital I grows when lower-cased; offsets stay in the original.
    let result = index.query(text("fix.ts")).await.expect("query");
    assert_eq!(result.items[0].matches[0].ranges, [[9, 15]]);
}

#[tokio::test]
async fn invalid_updates_publish_nothing_and_close_rejects() {
    let index = SearchIndex::new();
    index
        .update(upsert(vec![document("a", &[("name", "alpha")])]))
        .await
        .expect("update");
    let duplicate = vec![
        document("b", &[("name", "beta")]),
        document("b", &[("name", "beta")]),
    ];
    assert_eq!(
        index.update(upsert(duplicate)).await,
        Err(invalid("Duplicate search document id in update"))
    );
    let missing = SearchUpdate {
        upsert: Vec::new(),
        remove: vec!["nothing".to_string()],
    };
    assert_eq!(index.update(missing).await, Ok(1));
    index.close().await;
    index.close().await;
    assert!(matches!(
        index.query(text("alpha")).await,
        Err(SearchIndexError::Closed)
    ));
}
