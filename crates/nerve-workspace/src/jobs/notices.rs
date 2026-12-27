//! The bell notices of background jobs. Routine runs stay out of the bell: a job reports
//! only what the user must act on, and clears it once resolved.

use nerve_pi::accounts::refresh::JobNotices;

use super::JobDefinition;
use crate::activity::{Activities, Notice};

/// Consecutive failures before the user is told.
const NOTICE_AFTER_FAILURES: u32 = 3;
const SETTINGS_PAGE: &str = "background-jobs";

#[derive(Clone)]
pub struct JobBell(Activities);

fn notice_id(job: &str, key: &str) -> String {
    format!("activity_background_job_{job}_{key}")
}

impl JobBell {
    pub fn new(activities: Activities) -> Self {
        Self(activities)
    }

    fn notice(&self, job: &str, key: &str, title: &str, message: Option<&str>, page: &str) {
        let reported = self.0.report_notice(Notice {
            id: notice_id(job, key),
            kind: format!("background-job.{job}"),
            title: title.to_owned(),
            message: message.map(str::to_owned),
            settings_page: Some(page.to_owned()),
            ..Default::default()
        });
        if let Err(error) = reported {
            tracing::warn!("A background job notice failed: {error}");
        }
    }

    pub(super) fn outcome(&self, job: &JobDefinition, failures: u32, error: Option<&str>) {
        if failures >= NOTICE_AFTER_FAILURES {
            let title = format!("{} keeps failing", job.label);
            self.notice(&job.id, "failing", &title, error, SETTINGS_PAGE);
        } else if failures == 0 {
            self.clear(&job.id, "failing");
        }
    }
}

/// `key` names one problem (an account id); `settings_page` is where the user fixes it.
impl JobNotices for JobBell {
    fn report(&self, job: &str, key: &str, title: &str, message: &str, settings_page: &str) {
        self.notice(job, key, title, Some(message), settings_page);
    }

    fn clear(&self, job: &str, key: &str) {
        self.0.remove_notice(&notice_id(job, key));
    }
}
