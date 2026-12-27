//! The inline and overflow budgets of each result profile.

use nerve_contracts::AgentResultProfileId;

use crate::output::DEFAULT_MAX_BYTES;

/// `SUBAGENT_REPORT_INLINE_BYTES` of `@nervekit/contracts/subagents`.
const SUBAGENT_REPORT_INLINE_BYTES: usize = 50 * 1024;

#[derive(Debug, Clone, Copy)]
pub struct Budget {
    pub max_lines: usize,
    pub max_bytes: usize,
    pub max_content_lines: Option<usize>,
    pub max_items: Option<usize>,
    /// Share of a head/tail view given to the head.
    pub head_share: Option<f64>,
}

const fn budget(max_lines: usize, max_bytes: usize) -> Budget {
    Budget {
        max_lines,
        max_bytes,
        max_content_lines: None,
        max_items: None,
        head_share: None,
    }
}

const fn items(max_lines: usize, max_bytes: usize, max_items: usize) -> Budget {
    let mut value = budget(max_lines, max_bytes);
    value.max_items = Some(max_items);
    value
}

/// Process output: size decides; the line ceiling only guards many-short-line output.
const PROCESS_OVERFLOW: Budget = Budget {
    head_share: Some(0.2),
    ..budget(200, 8_000)
};

/// `read` already bounds pages to 50 KiB; leave room for its range and continuation notices.
const SOURCE_TEXT: Budget = budget(5_010, DEFAULT_MAX_BYTES + 2_048);

const DELEGATION_REPORT: Budget = budget(5_000, SUBAGENT_REPORT_INLINE_BYTES + 4_096);

const HUMAN_RESPONSE: Budget = Budget {
    max_content_lines: Some(200),
    ..budget(202, 24_000)
};

/// The budget used while the result still fits as it is.
pub fn inline(profile: AgentResultProfileId) -> Budget {
    use AgentResultProfileId as P;
    match profile {
        P::ProcessOutput => budget(400, 12_000),
        P::ScriptOutput => budget(600, 24_000),
        P::NetworkProse => budget(120, 16_000),
        P::PrimaryFileResult => budget(80, 8_000),
        _ => same(profile),
    }
}

/// The budget of a reduced view.
pub fn overflow(profile: AgentResultProfileId) -> Budget {
    use AgentResultProfileId as P;
    match profile {
        P::ProcessOutput | P::ScriptOutput => PROCESS_OVERFLOW,
        P::NetworkProse | P::PrimaryFileResult => budget(12, 3_000),
        _ => same(profile),
    }
}

/// Profiles whose two budgets are one.
fn same(profile: AgentResultProfileId) -> Budget {
    use AgentResultProfileId as P;
    match profile {
        P::SourceText => SOURCE_TEXT,
        P::SearchMatches => budget(80, 16_000),
        P::FileListing => items(120, 12_000, 120),
        P::SearchSummaries => items(120, 12_000, 10),
        P::ResourceDetail => budget(160, 16_000),
        P::MutationAcknowledgement | P::TerminalOutcome => budget(40, 4_000),
        P::LifecycleState => budget(80, 8_000),
        P::DelegationReport => DELEGATION_REPORT,
        P::HumanResponse => HUMAN_RESPONSE,
        P::VisionExplanation => budget(100, 12_000),
        P::ProcessOutput
        | P::ScriptOutput
        | P::NetworkProse
        | P::PrimaryFileResult
        | P::ConservativeFallback => budget(200, 24_000),
    }
}
