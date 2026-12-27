//! Run status notices: a model request that failed (and will retry), a run
//! that failed for good or was interrupted (`run-status-notice.ts`).

use super::failure::{FailureCategory, normalize_run_failure};
use super::{Notice, NoticeChip, NoticeGlyph, NoticeKind, NoticeTone};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunNoticeState {
    Retrying,
    RetryExhausted,
    Failed,
    Interrupted,
}

/// What a stored `execution_state` event (or a failed assistant message)
/// says about the run (`RunStatusNotice`).
#[derive(Clone, Debug, PartialEq)]
pub struct RunNotice {
    pub state: RunNoticeState,
    pub error_message: Option<String>,
    pub failure_category: Option<FailureCategory>,
    pub http_status: Option<u16>,
    pub attempt: Option<u64>,
    pub max_retries: Option<u64>,
}

impl RunNotice {
    pub fn new(state: RunNoticeState) -> Self {
        Self {
            state,
            error_message: None,
            failure_category: None,
            http_status: None,
            attempt: None,
            max_retries: None,
        }
    }
}

fn attempt_chip(notice: &RunNotice) -> Option<NoticeChip> {
    let attempt = notice.attempt?;
    Some(NoticeChip::new(match notice.max_retries {
        Some(max) => format!("retry {attempt}/{max}"),
        None => format!("retry {attempt}"),
    }))
}

pub fn run_status_notice(notice: &RunNotice) -> Notice {
    let (message, category, http_status) = match notice
        .error_message
        .as_deref()
        .filter(|m| !m.trim().is_empty())
    {
        None => (
            None,
            notice.failure_category.unwrap_or(FailureCategory::Unknown),
            notice.http_status,
        ),
        Some(text) => {
            let normalized = normalize_run_failure(text, None);
            (
                Some(normalized.message),
                notice.failure_category.unwrap_or(normalized.category),
                notice.http_status.or(normalized.http_status),
            )
        }
    };
    let mut chips = vec![NoticeChip::toned("UI-only", NoticeTone::Neutral)];
    chips.extend(attempt_chip(notice));
    if let Some(status) = http_status.filter(|s| *s != 0) {
        chips.push(NoticeChip::mono(format!("HTTP {status}")));
    }
    // The live countdown belongs to the activity row; this card describes the
    // backoff and is replaced when the run resumes.
    let (badge, status_label) = match notice.state {
        RunNoticeState::Retrying => ("run_retrying", "Model request failed; waiting to retry"),
        RunNoticeState::Interrupted => ("run_interrupted", "Run interrupted"),
        RunNoticeState::Failed | RunNoticeState::RetryExhausted => ("run_failed", "Run failed"),
    };
    let mut out = Notice::new(
        NoticeKind::Run,
        NoticeTone::Destructive,
        NoticeGlyph::BellDot,
        badge,
        status_label,
    );
    out.arg = Some(category.label().to_string());
    out.error = message;
    out.chips = chips;
    out
}
