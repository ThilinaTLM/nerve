use gpui::TestAppContext;

use super::*;

#[gpui::test]
async fn reads_a_file_up_to_the_limit(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = std::env::temp_dir().join(format!("nerve-local-file-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("photo 1.jpg");
    std::fs::write(&path, b"12345").unwrap();

    let file = || LocalFile::new(path.clone());
    assert_eq!(file().name(), "photo 1.jpg");
    let cx = cx.to_async();
    assert_eq!(file().read(5, &cx).await.unwrap().1, b"12345");
    assert!(file().read(4, &cx).await.is_err());
    assert!(LocalFile::new(folder.clone()).read(5, &cx).await.is_err());
    std::fs::remove_dir_all(folder).unwrap();
}
