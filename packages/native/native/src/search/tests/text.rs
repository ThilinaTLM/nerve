use super::*;
#[test]
fn path_views_share_backing_and_preserve_lone_utf16_units() {
    let path: Text = vec![97, 47, 0xd800, 46, 116, 115].into();
    let segments = path.split_path();
    assert!(Arc::ptr_eq(&path.data, &segments[0].data));
    assert!(Arc::ptr_eq(&path.data, &segments[1].data));
    assert_eq!(&*segments[1], &[0xd800, 46, 116, 115]);
    assert!(Arc::ptr_eq(&path.data, &path.ascii_lower().data));
    let upper: Text = vec![65, 0xd800].into();
    let lower = upper.ascii_lower();
    assert_eq!(&*lower, &[97, 0xd800]);
    assert!(!Arc::ptr_eq(&upper.data, &lower.data));
}
