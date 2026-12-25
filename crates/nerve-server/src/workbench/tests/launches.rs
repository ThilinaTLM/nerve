use super::*;

#[tokio::test]
async fn logs_page_the_combined_output_of_a_run() {
    let dir = tempfile::tempdir().expect("temp dir");
    let log = dir.path().join("combined.log");
    std::fs::write(&log, "one\ntwo\nthree\n").expect("log");
    let files = OutputFiles {
        combined: Some(log),
        stdout: None,
        stderr: None,
    };
    let page = Projection
        .project_output_page(&files, "running", Some(1), Some(1))
        .await
        .expect("page");
    assert!(page.starts_with("two\nLines 2-2 of 3 (running)."), "{page}");
}
