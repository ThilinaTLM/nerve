use super::*;

#[test]
fn reading_widths_have_labels_and_serde_names() {
    assert_eq!(ReadingWidth::default(), ReadingWidth::Normal);
    assert_eq!(
        ReadingWidth::ALL.map(ReadingWidth::label),
        ["Narrow", "Normal", "Full"]
    );
    for width in ReadingWidth::ALL {
        let json = serde_json::to_string(&width).unwrap();
        assert_eq!(serde_json::from_str::<ReadingWidth>(&json).unwrap(), width);
    }
    assert_eq!(
        serde_json::from_str::<ReadingWidth>("\"narrow\"").unwrap(),
        ReadingWidth::Narrow
    );
}
