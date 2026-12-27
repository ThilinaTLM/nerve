use super::*;

fn wire(files: Vec<WireFile>) -> WireSnapshot {
    WireSnapshot {
        head_oid: None,
        branch: Some("main".into()),
        detached: false,
        upstream: None,
        ahead: None,
        behind: None,
        in_progress: vec!["merge".into()],
        files,
    }
}

fn file(path: &str, index: &str, untracked: bool) -> WireFile {
    WireFile {
        path: path.into(),
        renamed_from: None,
        index: index.into(),
        worktree: " ".into(),
        untracked,
        ignored: false,
    }
}

#[test]
fn counts_are_computed_and_bad_shapes_are_rejected() {
    let snapshot =
        checked_snapshot(wire(vec![file("a", "U", false), file("b", "?", true)])).expect("valid");
    let counts = snapshot.counts;
    assert_eq!(
        (counts.staged, counts.conflicted, counts.untracked),
        (1, 1, 1)
    );
    for bad in [
        vec![file("../a", "M", false)],
        vec![file("C:\\a", "M", false)],
        vec![file("a", "X", false)],
        vec![file("a", "M", false), file("a", "M", false)],
    ] {
        assert!(checked_snapshot(wire(bad)).is_err());
    }
}

#[test]
fn failures_cross_as_a_category_only() {
    let identity = Identity {
        work_dir: "/a".into(),
        git_dir: "/a/.git".into(),
        common_dir: "/a/.git".into(),
    };
    let line = Frame::failure(ErrorKind::NotRepository).serialize();
    let error = parse_frame(line.as_bytes(), &identity).expect_err("failure");
    assert_eq!(error.category, ErrorKind::NotRepository);
    assert_eq!(error.message, "Isolated Git read failed.");
    let other = parse_frame(b"{\"version\":2,\"ok\":true}\n", &identity).expect_err("version");
    assert_eq!(other.category, ErrorKind::Corrupt);
}
