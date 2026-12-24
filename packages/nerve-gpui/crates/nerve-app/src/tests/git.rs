use super::*;

#[test]
fn a_superseded_refresh_is_not_an_error() {
    let protocol = |message: &str| ClientError::Protocol {
        code: "InternalError".into(),
        message: message.into(),
        details: Default::default(),
    };
    assert!(is_superseded(&protocol("Git refresh superseded")));
    assert!(!is_superseded(&protocol("Not a git repository")));
    assert!(!is_superseded(&ClientError::Timeout));
}
