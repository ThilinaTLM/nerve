use super::*;

fn pair(key: &str, value: &str) -> Field {
    Field {
        key: key.into(),
        value: value.into(),
    }
}

#[test]
fn yaml_fields_read_plain_quoted_and_folded_values() {
    let text = "---\nname: nerve-qa\ntitle: \"A: B\"\ndescription: >-\n  Use when you\n  need to see.\n\nother: x\n---\n# Body\n";
    assert_eq!(
        fields(text),
        [
            pair("name", "nerve-qa"),
            pair("title", "A: B"),
            pair("description", "Use when you need to see."),
            pair("other", "x"),
        ]
    );
}

#[test]
fn nested_values_keep_their_lines_and_literals_their_breaks() {
    let text = "---\ntags:\n  - a\n  - b\nnote: |\n  one\n  two\n---\n";
    assert_eq!(
        fields(text),
        [pair("tags", "- a\n- b"), pair("note", "one\ntwo")]
    );
}

#[test]
fn toml_fields_and_missing_front_matter() {
    assert_eq!(
        fields("+++\ntitle = \"Hi\"\n+++\nbody"),
        [pair("title", "Hi")]
    );
    assert!(fields("# Title\n").is_empty());
}
