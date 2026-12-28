use super::*;

fn clip(mode: ClipMode) -> AppClip {
    AppClip::new(
        mode,
        vec![("src/a.rs".into(), false), ("docs".into(), true)],
        Path::new("/work/p"),
    )
}

#[test]
fn a_clip_carries_absolute_paths_as_text() {
    let c = clip(ClipMode::Copy);
    assert_eq!(c.text, "/work/p/src/a.rs\n/work/p/docs");
    assert_eq!(c.absolute[1], PathBuf::from("/work/p/docs"));
}

#[test]
fn our_own_text_or_files_mean_the_in_app_clipboard() {
    let c = clip(ClipMode::Cut);
    assert_eq!(
        classify_paste(Some(&c), Some(&c.text), &[]),
        PasteSource::InApp
    );
    assert_eq!(
        classify_paste(Some(&c), None, &c.absolute),
        PasteSource::InApp
    );
    // The platform kept nothing (it cannot store what we wrote).
    assert_eq!(classify_paste(Some(&c), None, &[]), PasteSource::InApp);
}

#[test]
fn something_copied_elsewhere_wins_over_the_in_app_clipboard() {
    let c = clip(ClipMode::Cut);
    let theirs = vec![PathBuf::from("/home/me/x.png")];
    assert_eq!(
        classify_paste(Some(&c), None, &theirs),
        PasteSource::External(theirs.clone())
    );
    assert_eq!(
        classify_paste(Some(&c), Some("hello"), &[]),
        PasteSource::Nothing
    );
    assert_eq!(
        classify_paste(None, None, &theirs),
        PasteSource::External(theirs)
    );
    assert_eq!(classify_paste(None, None, &[]), PasteSource::Nothing);
}

#[test]
fn a_windows_project_gives_windows_paths() {
    let c = AppClip::new(
        ClipMode::Copy,
        vec![("src/a.rs".into(), false)],
        Path::new(r"C:\proj"),
    );
    assert_eq!(c.text, r"C:\proj\src\a.rs");
}
