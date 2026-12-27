use std::sync::{Arc, Mutex};

use super::*;

#[derive(Default)]
struct Port {
    reported: Mutex<Vec<GitNotice>>,
    removed: Mutex<Vec<String>>,
}

impl GitNoticePort for Port {
    fn report_notice(&self, notice: GitNotice) {
        self.reported.lock().expect("reported").push(notice);
    }
    fn remove_notice(&self, id: &str) {
        self.removed.lock().expect("removed").push(id.to_owned());
    }
}

fn error(repo: &str, category: &str) -> GitProjectReadError {
    GitProjectReadError {
        repo: repo.to_owned(),
        category: category.to_owned(),
        message: "Repository data looks corrupt or unsupported.".to_owned(),
        detail: None,
        retryable: false,
    }
}

#[test]
fn one_notice_per_failing_repository_cleared_once_it_reads_again() {
    let port = Arc::new(Port::default());
    let notices = GitReadNotices::new(port.clone(), |_| Some("PPlied".to_owned()));
    let titles = || -> Vec<String> {
        let reported = port.reported.lock().expect("reported");
        reported.iter().map(|notice| notice.title.clone()).collect()
    };
    let removed = || port.removed.lock().expect("removed").clone();

    notices.report(
        "p",
        &[error("pplied-api", "corrupt"), error("x", "limit_exceeded")],
    );
    assert_eq!(titles(), ["Couldn't read pplied-api"]);
    notices.report(
        "p",
        &[error("pplied-api", "corrupt"), error("pplied-db", "io")],
    );
    assert_eq!(
        titles(),
        ["Couldn't read pplied-api", "Couldn't read pplied-db"]
    );
    notices.report("p", &[error("pplied-db", "io")]);
    assert_eq!(removed(), ["activity_git_read_p_pplied-api"]);
    notices.report("p", &[]);
    assert_eq!(
        removed(),
        [
            "activity_git_read_p_pplied-api",
            "activity_git_read_p_pplied-db"
        ]
    );
}
