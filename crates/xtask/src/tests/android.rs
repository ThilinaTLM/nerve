use super::*;

#[test]
fn a_newer_version_has_a_higher_code() {
    let code = |version| version_code(version).unwrap();
    assert_eq!(code("0.46.0"), 46_000);
    assert!(code("0.46.1") < code("0.47.0"));
    assert!(code("0.999.999") < code("1.0.0"));
    assert!(version_code("1.0").is_err());
    assert!(version_code("0.1000.0").is_err());
}
