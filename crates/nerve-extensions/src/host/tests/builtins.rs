use super::*;

#[test]
fn every_built_in_definition_loads() {
    let all = builtins().unwrap();
    let ids: Vec<&str> = all.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "web-search",
            "atlassian",
            "diagram",
            "imagegen",
            "image-explanation"
        ]
    );
    for extension in &all {
        for namespace in &extension.namespaces {
            for doc in &namespace.docs {
                assert!(extension.docs.contains_key(&doc.file), "{}", doc.file);
            }
        }
    }
    let migrate = &all[3].migrations[&2];
    let old = serde_json::from_str(r#"{ "backend": "openai", "quality": "low" }"#).unwrap();
    let new = migrate(old).unwrap();
    assert_eq!(new["model"]["modelId"], "gpt-image-2");
    assert_eq!(new["model"]["provider"], "openai");
}
