use super::*;

#[test]
fn reads_github_repositories_from_remote_urls() {
    for url in [
        "git@github.com:o/r.git",
        "https://github.com/o/r",
        "ssh://git@ssh.github.com:443/o/r.git/",
        " https://GitHub.com./o/r.git ",
    ] {
        let found = parse_github_repository_url(url).map(|r| (r.owner, r.repo));
        assert_eq!(found, Some(("o".into(), "r".into())), "{url}");
    }
    for url in [
        "https://example.com/o/r",
        "github.com:o/r",
        "git@github.com:o/r/extra",
        "/path/to/o/r",
        "",
    ] {
        assert_eq!(parse_github_repository_url(url), None, "{url}");
    }
}

#[test]
fn prefers_the_origin_fetch_remote() {
    let found = parse_github_repository_remote(concat!(
        "up\thttps://github.com/up/r (fetch)\n",
        "origin\thttps://github.com/push/r (push)\n",
        "origin\thttps://github.com/me/r (fetch)\n",
    ));
    assert_eq!(found.map(|r| r.owner), Some("me".into()));
}
