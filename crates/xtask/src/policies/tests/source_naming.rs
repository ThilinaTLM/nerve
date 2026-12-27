use super::*;

#[test]
fn generic_names_are_refused_in_new_code() {
    assert!(violation("crates/x/src/utils.rs").is_some());
    assert!(violation("crates/nerve-pi/sidecar/src/types.ts").is_some());
    assert!(violation("crates/x/src/types.rs").is_none());
    assert!(violation("website/src/utils.ts").is_none());
}
