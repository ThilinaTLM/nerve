use super::*;
use serde_json::Value;

/// Expected values from the reference, see `golden.mjs` beside this file.
fn golden() -> Value {
    serde_json::from_str(include_str!("title.golden")).unwrap()
}

#[test]
fn titles_match_the_reference() {
    for case in golden()["titles"].as_array().unwrap() {
        let input = case[0].as_str().unwrap();
        assert_eq!(derive_title(input), case[1].as_str().unwrap(), "{input:?}");
    }
}

#[test]
fn model_input_and_answers_match_the_reference() {
    let golden = golden();
    for case in golden["inputs"].as_array().unwrap() {
        let input = case[0].as_str().unwrap();
        let prepared = prepare_input(input);
        assert_eq!(prepared, case[1].as_str().unwrap(), "{input:?}");
        assert_eq!(has_meaningful_input(&prepared), case[2], "{input:?}");
    }
    for case in golden["answers"].as_array().unwrap() {
        let output = case[0].as_str().unwrap();
        let source = case[1].as_str().unwrap();
        assert_eq!(
            validate_title(output, source).as_deref(),
            case[2].as_str(),
            "{output:?}"
        );
    }
}
