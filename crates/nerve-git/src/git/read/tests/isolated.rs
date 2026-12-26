//! The helper is the `reader_child` example, which `cargo test` builds.

use super::*;
use crate::git::project::discover;
use crate::git::test_support::Fixture;

fn reader() -> IsolatedReader {
    let name = format!("examples/reader_child{}", std::env::consts::EXE_SUFFIX);
    let test = std::env::current_exe().expect("test binary");
    let program = test
        .ancestors()
        .map(|directory| directory.join(&name))
        .find(|path| path.is_file())
        .expect("the reader_child example");
    IsolatedReader::new(ReaderLaunch {
        program: program.to_string_lossy().into_owned(),
        args: Vec::new(),
    })
}

fn repository(fixture: &Fixture) -> Repository {
    discover(fixture.path(), &Default::default())
        .expect("discovery")
        .repositories
        .remove(0)
}

#[cfg(unix)]
#[tokio::test]
async fn reads_through_the_filter_and_kills_a_hanging_one() {
    let fixture = Fixture::new();
    fixture.commit();
    let marker = fixture.selected_filter();
    // The same size, so status must run the filter to compare.
    crate::git::test_support::write(fixture.path.join("tracked.txt"), "BASE\n");
    let repository = repository(&fixture);
    let reader = reader();
    let cancel = CancellationToken::new();
    let snapshot = reader
        .read(&repository, IsolatedOptions::default(), &cancel)
        .await
        .expect("isolated read");
    assert_eq!(snapshot.counts.unstaged, 1);
    assert!(marker.is_file());

    // Ignores SIGTERM, so only the group kill ends it.
    fixture.git(&[
        "config",
        "filter.selected.clean",
        "trap '' TERM; sleep 30; cat",
    ]);
    let options = IsolatedOptions {
        timeout: Some(Duration::from_millis(500)),
        ..IsolatedOptions::default()
    };
    let started = Instant::now();
    let error = reader
        .read(&repository, options, &cancel)
        .await
        .expect_err("deadline");
    assert_eq!(error.message, "Isolated Git read exceeded its deadline.");
    assert!(started.elapsed() < Duration::from_secs(10));

    reader.close().await;
    let closed = reader
        .read(&repository, IsolatedOptions::default(), &cancel)
        .await;
    assert_eq!(
        closed.err().map(|error| error.category),
        Some(ErrorKind::Cancelled)
    );
}

#[tokio::test]
async fn another_repository_at_the_path_is_refused() {
    let fixture = Fixture::new();
    fixture.commit();
    let mut repository = repository(&fixture);
    repository.common_dir = fixture.root.to_string_lossy().into_owned();
    let error = reader()
        .read(
            &repository,
            IsolatedOptions::default(),
            &CancellationToken::new(),
        )
        .await
        .expect_err("identity");
    assert_eq!(error.category, ErrorKind::InvalidInput);
}
