use super::*;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn a_junction_buffer_holds_the_nt_and_the_shown_name() {
    let data = mount_point(&wide(r"C:\a")).unwrap();
    let field = |at: usize| u16::from_le_bytes([data[at], data[at + 1]]);
    assert_eq!(data[..4], 0xA000_0003_u32.to_le_bytes());
    assert_eq!(usize::from(field(4)), data.len() - 8);
    // Substitute offset and length, print offset and length.
    assert_eq!([field(8), field(10), field(12), field(14)], [0, 16, 18, 8]);
    let names: Vec<u16> = (16..data.len()).step_by(2).map(field).collect();
    assert_eq!(names, wide("\\??\\C:\\a\0C:\\a\0"));
    assert!(mount_point(&wide(r"\\server\share")).is_none());
}

/// Junctions need no privilege, so this runs on every Windows machine.
#[cfg(windows)]
#[test]
fn a_junction_is_copied_and_removed_without_its_target() {
    let root = tempfile::tempdir().unwrap();
    let root = nerve_compat::path::realpath(root.path()).unwrap();
    let (target, junction, copy) = (root.join("target"), root.join("j"), root.join("copy"));
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("kept"), "x").unwrap();
    create_junction(&target, &junction).unwrap();
    let info = std::fs::symlink_metadata(&junction).unwrap();
    assert!(is_directory_link(&info));
    copy_link(&junction, &info, &copy).unwrap();
    assert!(copy.join("kept").exists());
    std::fs::remove_dir(&junction).unwrap();
    std::fs::remove_dir(&copy).unwrap();
    assert!(target.join("kept").exists());
}
