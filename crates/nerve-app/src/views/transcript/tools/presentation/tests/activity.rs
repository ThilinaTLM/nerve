use super::*;
use crate::transcript::rows::ToolSupervision;

use super::super::arguments::{ArgRegion, Placeholder, SkeletonVariant};

fn input(status: ToolStatus, region: ArgRegion) -> SectionsInput {
    SectionsInput {
        status,
        region,
        has_argument_body: true,
        has_durable_body: false,
        has_approval: false,
        interactive: false,
        placeholder: None,
        footer_items: 0,
        has_details_action: false,
        has_error: false,
    }
}

#[test]
fn cancellation_is_shown_apart_from_failure_without_pulsing() {
    let stage = |status| {
        let mut row =
            super::super::tests::call("bash", serde_json::json!({}), serde_json::Value::Null);
        row.status = status;
        visual_stage(&row)
    };
    assert_eq!(stage(ToolStatus::Cancelled), VisualStage::Cancelled);
    assert_eq!(
        visible_stage(VisualStage::Cancelled, false),
        VisualStage::Cancelled
    );
    assert_eq!(stage(ToolStatus::Failed), VisualStage::Failed);
    assert_eq!(stage(ToolStatus::Denied), VisualStage::Failed);
    let (tone, pulse, _, label) = stage_indicator(VisualStage::Cancelled).unwrap();
    assert_eq!((tone, pulse, label), (Tone::Warning, false, "Cancelled"));
}

#[test]
fn rejected_context_is_hidden_but_error_and_details_stay() {
    for status in [
        ToolStatus::Failed,
        ToolStatus::Denied,
        ToolStatus::Cancelled,
    ] {
        let sections = derive_sections(&SectionsInput {
            has_error: true,
            has_details_action: true,
            ..input(status, ArgRegion::UntilSettled)
        });
        assert!(!sections.argument_visible, "{status:?}");
        assert!(sections.error_visible);
        assert_eq!(sections.result_mode, ResultMode::None);
        assert!(sections.footer_visible);
    }
}

#[test]
fn argument_context_stays_before_output_and_gives_way_to_results() {
    for status in [
        ToolStatus::Pending,
        ToolStatus::AwaitingApproval,
        ToolStatus::Running,
        ToolStatus::Completed,
    ] {
        let sections = derive_sections(&input(status, ArgRegion::UntilSettled));
        assert_eq!(
            sections.argument_visible,
            status != ToolStatus::Completed,
            "{status:?}"
        );
    }
    assert!(
        derive_sections(&input(ToolStatus::Drafting, ArgRegion::UntilSettled)).argument_visible
    );
}

#[test]
fn failure_keeps_input_context_for_other_policies() {
    for region in [ArgRegion::Persistent, ArgRegion::UntilResult] {
        assert!(derive_sections(&input(ToolStatus::Failed, region)).argument_visible);
    }
}

#[test]
fn running_calls_without_output_show_the_skeleton_only_when_declared() {
    let placeholder = Some(Placeholder {
        variant: SkeletonVariant::Text,
        rows: 2,
    });
    let with = derive_sections(&SectionsInput {
        placeholder,
        ..input(ToolStatus::Running, ArgRegion::Persistent)
    });
    assert_eq!(with.result_mode, ResultMode::Placeholder);
    let without = derive_sections(&input(ToolStatus::Running, ArgRegion::Persistent));
    assert_eq!(without.result_mode, ResultMode::None);
}

#[test]
fn footer_stays_through_approval_but_not_interactive_tools() {
    let base = SectionsInput {
        footer_items: 1,
        ..input(ToolStatus::AwaitingApproval, ArgRegion::Persistent)
    };
    assert!(
        derive_sections(&SectionsInput {
            has_approval: true,
            ..base
        })
        .footer_visible
    );
    let base = SectionsInput {
        footer_items: 1,
        ..input(ToolStatus::AwaitingApproval, ArgRegion::Persistent)
    };
    assert!(
        !derive_sections(&SectionsInput {
            interactive: true,
            ..base
        })
        .footer_visible
    );
}

#[test]
fn lead_stage_separates_denied_from_failed() {
    assert_eq!(
        lead_stage_for(VisualStage::Failed, ToolStatus::Denied, false),
        LeadStage::Denied
    );
    assert_eq!(
        lead_stage_for(VisualStage::Failed, ToolStatus::Failed, false),
        LeadStage::Failed
    );
    assert_eq!(
        lead_stage_for(VisualStage::Interaction, ToolStatus::AwaitingInput, false),
        LeadStage::WaitingForUser
    );
    assert_eq!(
        lead_stage_for(VisualStage::Executing, ToolStatus::Running, false),
        LeadStage::Running
    );
    assert_eq!(
        lead_stage_for(VisualStage::Completed, ToolStatus::Completed, true),
        LeadStage::Dismissed
    );
}

fn lead(stage: LeadStage, started: Option<i64>, settled: Option<i64>, now: i64) -> Chip {
    LeadInput {
        stage,
        started_ms: started,
        settled_ms: settled,
    }
    .chip(now)
}

#[test]
fn lead_chip_morphs_under_one_key() {
    let chips: Vec<Chip> = [
        LeadStage::Drafting,
        LeadStage::Supervising,
        LeadStage::Approval,
        LeadStage::Queued,
    ]
    .into_iter()
    .map(|s| lead(s, None, None, 0))
    .collect();
    let texts: Vec<&str> = chips.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["drafting", "checking", "needs approval", "queued"]);
    let tones: Vec<Tone> = chips.iter().map(|c| c.tone).collect();
    assert_eq!(
        tones,
        [Tone::Neutral, Tone::Neutral, Tone::Warning, Tone::Info]
    );
    assert!(chips.iter().all(|c| c.key == "lead"));
}

#[test]
fn lead_chip_shows_a_live_clock_then_the_final_duration() {
    let running = lead(LeadStage::Running, Some(1_000), None, 66_500);
    assert_eq!((running.text.as_str(), running.tone), ("1:05", Tone::Info));
    assert_eq!(lead(LeadStage::Running, None, None, 5_000).text, "0:00");
    assert_eq!(
        lead(LeadStage::Completed, Some(0), Some(4_200), 0).text,
        "4.2s"
    );
    assert_eq!(lead(LeadStage::Failed, Some(0), Some(840), 0).text, "840ms");
    assert_eq!(lead(LeadStage::Completed, None, None, 0).text, "completed");
    let failed = lead(LeadStage::Failed, None, None, 0);
    assert_eq!(
        (failed.text.as_str(), failed.tone),
        ("failed", Tone::Destructive)
    );
}

#[test]
fn risk_chip_appears_only_when_approval_was_required() {
    let supervision = |approval, risk: &str| ToolSupervision {
        needs_approval: approval,
        effective_risk: Some(risk.into()),
        operations: Vec::new(),
    };
    assert!(risk_chip(Some(&supervision(false, "destructive"))).is_none());
    assert!(risk_chip(None).is_none());
    let chip = risk_chip(Some(&supervision(true, "destructive"))).unwrap();
    assert_eq!(
        (chip.key.as_str(), chip.text.as_str(), chip.tone),
        ("risk", "destructive", Tone::Destructive)
    );
    let chip = risk_chip(Some(&supervision(true, "external_write"))).unwrap();
    assert_eq!(
        (chip.text.as_str(), chip.tone),
        ("external write", Tone::Warning)
    );
}
