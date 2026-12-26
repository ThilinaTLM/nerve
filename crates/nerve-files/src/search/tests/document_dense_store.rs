use super::*;
fn doc(id: &str) -> Document {
    Document {
        id: id.encode_utf16().collect(),
        kind: vec![1],
        fields: vec![Field::Text {
            key: FieldKey::Name,
            value: vec![120].into(),
            lower: vec![120].into(),
            alignment: None,
        }],
    }
}
#[test]
fn replacement_and_swap_removal_keep_positions_dense_under_churn() {
    let flag = AtomicBool::new(false);
    let mut engine = Engine::default();
    engine
        .stage(vec![doc("a"), doc("b"), doc("c")], vec![], &flag)
        .unwrap();
    engine.commit(&flag).unwrap();
    engine
        .stage(vec![doc("d"), doc("c")], vec![vec![98]], &flag)
        .unwrap();
    engine.commit(&flag).unwrap();
    for i in 0..200 {
        let removed = engine.documents[0].id.clone();
        engine
            .stage(vec![doc(&format!("id:{i}"))], vec![removed], &flag)
            .unwrap();
        engine.commit(&flag).unwrap();
        assert_eq!(engine.documents.len(), 3);
        assert_eq!(engine.positions.len(), 3);
        for (position, document) in engine.documents.iter().enumerate() {
            assert_eq!(engine.positions.get(&document.id), Some(&position));
        }
        let empty: Text = Vec::new().into();
        let query = Query {
            value: empty.clone(),
            lower: empty.clone(),
            path: empty,
            aligned: None,
            folder: false,
            ordered: false,
            terms: vec![],
        };
        let result = engine.query(&query, None, None, 64, &flag).unwrap();
        assert_eq!(result.items.len(), 3);
        assert!(result.items.windows(2).all(|pair| pair[0].id < pair[1].id));
    }
}
