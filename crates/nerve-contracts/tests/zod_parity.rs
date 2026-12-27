//! Cases where the port once accepted or refused what zod does not.

use nerve_contracts::{
    ApplicationSettingsPatch, FilesystemProjectContentMatch, NerveHomeManifest, SettingsSchema,
    normalize,
};
use serde_json::{Value, from_str};

fn value(text: &str) -> Value {
    from_str(text).unwrap()
}

#[test]
fn a_patched_public_url_is_a_url_or_empty() {
    let patch = |url: &str| {
        let input = value(&format!(r#"{{"network":{{"publicUrl":"{url}"}}}}"#));
        normalize::<ApplicationSettingsPatch>(&input)
    };
    assert!(patch("").is_ok());
    assert!(patch(" ").is_err());
    assert!(patch("x.lock").is_err());
    assert_eq!(
        patch(" https://a.b ").unwrap()["network"]["publicUrl"],
        "https://a.b"
    );
}

#[test]
fn tuple_elements_keep_their_integer_rule() {
    let input = value(r#"{"line":1,"text":"a","ranges":[[0.5,1]]}"#);
    assert!(normalize::<FilesystemProjectContentMatch>(&input).is_err());
}

#[test]
fn a_manifest_version_written_as_a_float_is_read() {
    let input = value(r#"{"format":"nerve-home","version":1.0}"#);
    assert!(normalize::<NerveHomeManifest>(&input).is_ok());
}

#[test]
fn a_check_on_a_tagged_variant_runs() {
    let schema = |field: &str| {
        value(&format!(
            r#"{{"fields":{{"a":{{"type":"account",{field}}}}}}}"#
        ))
    };
    assert!(normalize::<SettingsSchema>(&schema(r#""label":"x""#)).is_err());
    assert!(normalize::<SettingsSchema>(&schema(r#""label":"x","kind":"github""#)).is_ok());
}
