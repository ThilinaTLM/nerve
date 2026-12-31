use super::*;

fn rerun(notes: &[&str]) -> bool {
    let failed: Vec<FailedJob> = notes
        .iter()
        .map(|notes| FailedJob::new("job", (*notes).to_owned()))
        .collect();
    can_rerun(&failed.iter().collect::<Vec<_>>())
}

#[test]
fn the_next_version_raises_one_part() {
    assert_eq!(next_version("0.47.3", "patch").unwrap(), "0.47.4");
    assert_eq!(next_version("0.47.3", "minor").unwrap(), "0.48.0");
    assert!(next_version("0.47.3", "major").is_err());
}

#[test]
fn only_failures_of_github_run_again() {
    let capacity = "The job was not acquired by Runner of type hosted even after multiple attempts";
    let download = "Unable to download artifact(s): Unable to download and extract artifact: \
        Artifact download failed after 5 retries.";
    let code = "Process completed with exit code 1.";
    assert!(rerun(&[capacity, download]));
    assert!(!rerun(&[capacity, code]));
    // A run cancelled by hand has jobs without a note, or none.
    assert!(!rerun(&[""]));
    assert!(!rerun(&[]));
}

#[test]
fn only_a_real_cut_has_a_version_to_publish() {
    assert_eq!(cut_version("Cut release v0.47.3 (main)"), Some("0.47.3"));
    assert_eq!(cut_version("Release dry run v0.47.3 (main)"), None);
    assert_eq!(cut_version("Publish v0.47.3 to staging"), None);
}
