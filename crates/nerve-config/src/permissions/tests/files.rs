use super::*;

#[test]
fn a_project_overlay_points_at_the_member_that_is_wrong() {
    let identity = Identity {
        scope: "project",
        document: "permissions.json".to_owned(),
        kind: "permission-overlay",
    };
    let content = FileContent::Bytes(br#"{"version":1,"overlays":[]}"#.to_vec());
    let problems = parse(&identity, &content).err().unwrap();
    assert_eq!(problems[0]["pointer"], "/version");
    assert_eq!(problems[0]["message"], "Invalid input: expected 4");
}
