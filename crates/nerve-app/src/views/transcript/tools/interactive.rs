//! Where the interactive views meet the shared card: ask_user, plan_present
//! and the sub-agent tools own their sheet and footer chips ([`parts`]), and
//! a call that waits for approval or a configuration repair gets its
//! decision controls in the footer, whatever the tool ([`finish`]).

use gpui::{
    AnyElement, App, EntityId, IntoElement, ParentElement, SharedString, Styled, Window, div,
};
use nerve_ui::prelude::*;

use super::card::{CardAction, Chip, PrimaryArg, ToolCard};
use super::presentation::activity::{LeadInput, LeadStage};
use super::presentation::interactive::configuration_block;
use super::presentation::{PresentCtx, ResultMode, ToolPresentation};
use super::{ToolContext, approval, ask_user, card, card_chip, now_ms, plan, subagent};
use crate::transcript::rows::{ToolRow, ToolStatus};

/// What an interactive view puts in its card.
pub(super) struct Parts {
    /// Replaces the shared sheet sections (the error still follows).
    sections: Vec<AnyElement>,
    primary: Option<PrimaryArg>,
    /// Replaces the footer chips; `None` keeps the shared ones.
    chips: Option<Vec<Chip>>,
    actions: Vec<CardAction>,
    buttons: Option<AnyElement>,
}

/// A call that waits for the user, as the phone's answer panel shows it.
pub struct Waiting {
    pub icon: IconName,
    pub title: SharedString,
    /// Which part of the request this is: another one starts at its top.
    pub part: usize,
    pub sections: Vec<AnyElement>,
    pub actions: AnyElement,
}

/// Whether the call waits for the user.
pub fn is_waiting(row: &ToolRow) -> bool {
    row.record_id.is_some()
        && (matches!(
            row.status,
            ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput
        ) || configuration_block(row).is_some())
}

/// On a phone the answer panel has the controls of a waiting call, so its
/// card has none.
fn answered_below(row: &ToolRow) -> bool {
    nerve_ui::phone::touch_sizes() && is_waiting(row)
}

/// What the answer panel shows for `row`; `None` if it waits for nothing the
/// panel knows.
pub fn waiting(
    row: &ToolRow,
    cwd: &str,
    conversation_id: &str,
    view: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Waiting> {
    let id = format!("answer:{}", row.record_id.as_deref()?);
    if row.name == "ask_user" && row.status == ToolStatus::AwaitingInput {
        return ask_user::panel(row, &id, conversation_id, view, window, cx);
    }
    if plan::owns(row)
        && let Some(waiting) = plan::panel(row, &id, view, cx)
    {
        return Some(waiting);
    }
    let overlay = approval::overlay(row, &id, conversation_id, view, cx)?;
    let blocked = overlay.sections.is_some();
    let sections = overlay.sections.unwrap_or_else(|| {
        let declared = (!super::presentation::arguments::is_core_tool(&row.name))
            .then(|| super::extension::ExtensionTools::declared(&row.name, cx))
            .flatten();
        let pres = super::presentation::present(
            row,
            &PresentCtx {
                cwd,
                queued_visible: false,
                extension: declared.as_deref(),
            },
        );
        // The whole request: the user should see what they allow.
        let mut sections: Vec<AnyElement> = pres
            .body
            .iter()
            .take(usize::from(pres.sections.argument_visible))
            .enumerate()
            .flat_map(|(ix, section)| super::sections::render(&id, ix, section, true, cx))
            .collect();
        let what = (pres.primary)
            // A file is not named by the text that goes into it.
            .filter(|what| sections.is_empty() || what.open_path.is_some());
        sections.insert(
            0,
            card::section()
                .gap_1()
                .child(Label::new(pres.name).weight(gpui::FontWeight::MEDIUM))
                .children(what.map(|what| div().font_mono().child(what.text)))
                .into_any_element(),
        );
        sections.extend(
            approval::reason(row)
                .filter(|reason| !names_a_rule(reason))
                .map(|reason| {
                    card::section()
                        .child(
                            Label::new(reason)
                                .role(TextRole::Ui)
                                .color(TextColor::Muted),
                        )
                        .into_any_element()
                }),
        );
        sections
    });
    Some(Waiting {
        icon: IconName::ShieldAlert,
        title: if blocked {
            "Configuration blocked"
        } else {
            "Approval needed"
        }
        .into(),
        part: 0,
        sections,
        actions: overlay.actions,
    })
}

/// Whether the reason is only the one the policy makes up for a rule without a
/// description (`nerve-tools`, `policy/evaluate.rs`). It has the rule's id,
/// which tells the user nothing they can decide by.
fn names_a_rule(reason: &str) -> bool {
    reason.starts_with("Rule '") && reason.ends_with(" requires approval for this request.")
}

/// The parts of an interactive tool's card, or `None` for the shared card.
pub(super) fn parts(
    row: &ToolRow,
    pres: &ToolPresentation,
    ctx: &ToolContext,
    view: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Parts> {
    let id = ctx.id.as_str();
    let now = now_ms();
    match row.name.as_str() {
        "ask_user" => {
            let ask = ask_user::render(
                row,
                id,
                &ctx.conversation_id,
                answered_below(row),
                view,
                window,
                cx,
            );
            // ask_user always shows its footer: the lead chip reads
            // "dismissed" once the questions were dismissed.
            let mut chips = pres.footer_chips(now);
            if ask.dismissed && pres.lead.stage == LeadStage::Completed {
                chips[0] = LeadInput {
                    stage: LeadStage::Dismissed,
                    ..pres.lead
                }
                .chip(now);
            }
            let mut chips: Vec<Chip> = chips.into_iter().map(card_chip).collect();
            if let Some((text, all)) = ask.answered {
                let tone = if all {
                    nerve_ui::Tone::Success
                } else {
                    nerve_ui::Tone::Warning
                };
                chips.push(Chip::new(text).tone(tone));
            }
            Some(Parts {
                sections: ask.sections,
                primary: None,
                chips: Some(chips),
                actions: Vec::new(),
                buttons: ask.actions,
            })
        }
        "plan_present" if plan::owns(row) => {
            let plan = plan::render(row, id, view, cx)?;
            Some(Parts {
                sections: plan.sections,
                primary: None,
                chips: Some(plan.chips),
                actions: plan.actions,
                buttons: plan.buttons,
            })
        }
        name if subagent::is_subagent_tool(name) => {
            let sub = subagent::render(row, id, &ctx.conversation_id, now, cx);
            let mut chips = None;
            if pres.sections.footer_visible && row.status != ToolStatus::Drafting {
                let mut list = vec![pres.lead.chip(now)];
                list.extend(pres.risk.clone());
                chips = Some(list.into_iter().map(card_chip).chain(sub.chips).collect());
            }
            // A failed status call shows only its error; the prompt and stop
            // rows are the call's arguments and stay in every state.
            let sections = if row.name == "subagent_status"
                && pres.sections.result_mode != ResultMode::Output
            {
                Vec::new()
            } else {
                sub.sections
            };
            Some(Parts {
                sections,
                primary: sub.primary.map(|text| PrimaryArg {
                    text: text.into(),
                    open: None,
                }),
                chips,
                actions: Vec::new(),
                buttons: None,
            })
        }
        _ => None,
    }
}

/// Puts the sheet and footer chips on `card`: the interactive view's parts
/// when it has them, and the decision controls of a call that waits for
/// approval or a configuration repair.
#[allow(clippy::too_many_arguments)]
pub(super) fn finish(
    mut card: ToolCard,
    mut sheet: Vec<AnyElement>,
    custom: Option<Parts>,
    row: &ToolRow,
    pres: &ToolPresentation,
    id: &str,
    conversation_id: &str,
    view: EntityId,
    cx: &mut App,
) -> ToolCard {
    let below = answered_below(row);
    let mut meta: Option<Vec<Chip>> = pres.sections.footer_visible.then(|| {
        pres.footer_chips(now_ms())
            .into_iter()
            .map(card_chip)
            .collect()
    });
    if let Some(custom) = custom {
        sheet = custom.sections;
        if pres.sections.error_visible
            && let Some(error) = &pres.error
        {
            sheet.push(card::error_section(error.clone(), cx));
        }
        if let Some(primary) = custom.primary {
            card = card.arg(Some(primary));
        }
        if let Some(chips) = custom.chips {
            meta = Some(chips);
        }
        for action in custom.actions {
            card = card.action(action);
        }
        if let Some(buttons) = custom.buttons.filter(|_| !below) {
            card = card.extra_actions(buttons);
        }
    }
    if let Some(overlay) = approval::overlay(row, id, conversation_id, view, cx) {
        if let Some(sections) = overlay.sections {
            sheet = sections;
        }
        if !below {
            card = card.extra_actions(overlay.actions);
        }
        if meta.is_none() {
            meta = Some(
                pres.footer_chips(now_ms())
                    .into_iter()
                    .map(card_chip)
                    .collect(),
            );
        }
    }
    if below {
        card = card.extra_actions(
            Label::new("Answer below")
                .role(TextRole::Ui)
                .color(TextColor::Muted),
        );
    }
    card = card.sections(sheet);
    if let Some(meta) = meta {
        card = card.meta(meta);
    }
    card
}
