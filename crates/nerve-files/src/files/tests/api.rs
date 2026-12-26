use std::time::Duration;

use super::*;
use crate::test_support::tempdir;

fn options(pattern: &str) -> GrepOptions {
    GrepOptions {
        pattern: pattern.to_string(),
        limit: 10,
        ..GrepOptions::default()
    }
}

#[tokio::test]
async fn reports_structured_errors() {
    let root = tempdir("search-errors");
    std::fs::write(root.join("a.txt"), "alpha\n").expect("write");
    let run = |options: GrepOptions, token: CancellationToken| {
        let root = root.clone();
        async move { grep(root.clone(), vec![root], options, &token).await }
    };

    let found = run(options("alp"), CancellationToken::new()).await;
    assert_eq!(found.expect("search").total_matches, 1);

    let invalid = run(options("ab("), CancellationToken::new()).await;
    assert!(
        matches!(invalid, Err(SearchError::InvalidPattern { .. })),
        "{invalid:?}"
    );

    let mut late = options("alp");
    late.timeout = Some(Duration::ZERO);
    let late = run(late, CancellationToken::new()).await;
    assert_eq!(late.map(|_| ()), Err(SearchError::Timeout(None)));

    let token = CancellationToken::new();
    token.cancel();
    let cancelled = run(options("alp"), token).await;
    assert_eq!(cancelled.map(|_| ()), Err(SearchError::Cancelled));
}
