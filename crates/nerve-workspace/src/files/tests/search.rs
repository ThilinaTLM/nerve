use super::*;

#[test]
fn an_invalid_pattern_is_a_structured_refusal_with_its_column() {
    let pattern = |column| SearchError::InvalidPattern {
        description: "Unclosed character class".into(),
        column,
    };
    let error = search_error(pattern(Some(3)));
    assert_eq!(
        (error.status, error.code.as_str()),
        (422, "INVALID_SEARCH_PATTERN")
    );
    assert_eq!(error.message, "Unclosed character class");
    assert_eq!(
        error.details.as_deref(),
        Some(&json!({ "code": "INVALID_SEARCH_PATTERN", "column": 3 })),
    );
    let without = search_error(pattern(None));
    assert_eq!(
        without.details.as_deref(),
        Some(&json!({ "code": "INVALID_SEARCH_PATTERN" })),
    );
}
