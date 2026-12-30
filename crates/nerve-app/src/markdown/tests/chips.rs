use super::*;

#[test]
fn a_label_that_fits_is_whole() {
    assert_eq!(fit("Nine items", 10., |_| 1.), ("Nine items".into(), 10.));
}

#[test]
fn a_long_label_keeps_its_start() {
    assert_eq!(fit("Nine items", 6., |_| 1.), ("Nine…".into(), 6.));
    assert_eq!(fit("日本語日本語", 4., |_| 1.), ("日本語…".into(), 4.));
}
