//! Sub-agent cards (`SubagentToolView`, `EntityList`, `EntityRow` on the
//! web): prompt, status and stop all render one entity row per sub-agent: a
//! status dot, the name and profile, a follow-up mark, an Open pill and a
//! clamped body line (the prompt, `ctx 34% · active 20s ago`, the stop
//! outcome). A row naming a live sub-agent of the lead takes its dot from
//! the agent, and Open shows that child conversation, as the activity
//! island's Agents list does.

use gpui::{
    AnyElement, App, ElementId, Entity, Global, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, div, prelude::FluentBuilder,
    rems,
};
use nerve_ui::prelude::*;

use super::super::select::slots;
use super::OutputBlock;
use super::card::{Chip, section};
use super::chip_tone;
use super::presentation::interactive::{
    EntityItem, LiveState, SubagentRef, SubagentView, argument_entities, enrich_entities,
    find_subagent, parse_status_listing, status_entities, subagent_chips, subagent_view,
};
use super::skeleton::bar;
use crate::hub::Hub;
use crate::transcript::rows::{ToolRow, ToolStatus};

/// The hub, for the lead's live sub-agents and opening them. Installed by
/// the workspace.
pub struct SubagentHost(WeakEntity<Hub>);

impl Global for SubagentHost {}

pub fn install_subagent_host(hub: &Entity<Hub>, cx: &mut App) {
    cx.set_global(SubagentHost(hub.downgrade()));
}

/// The live sub-agents of `conversation_id`.
fn live_agents(conversation_id: &str, cx: &App) -> Vec<SubagentRef> {
    let Some(hub) = cx.try_global::<SubagentHost>().and_then(|h| h.0.upgrade()) else {
        return Vec::new();
    };
    let Some(conversation) = hub.read(cx).conversation(conversation_id, cx) else {
        return Vec::new();
    };
    conversation
        .read(cx)
        .children
        .iter()
        .map(|child| SubagentRef {
            id: child.id.clone(),
            name: child.title.clone(),
            state: LiveState::parse(&child.status.to_string()),
        })
        .collect()
}

fn open_conversation(id: String, cx: &mut App) {
    if let Some(hub) = cx.try_global::<SubagentHost>().and_then(|h| h.0.upgrade()) {
        hub.update(cx, |hub, cx| hub.open_agent(id, cx));
    }
}

/// What the card shows for a sub-agent call.
pub(super) struct SubagentParts {
    pub sections: Vec<AnyElement>,
    /// The header argument (`3 sub-agents`, the agent's name).
    pub primary: Option<String>,
    /// Footer chips after the lead and risk chips.
    pub chips: Vec<Chip>,
}

pub(super) fn is_subagent_tool(name: &str) -> bool {
    matches!(
        name,
        "subagent_prompt" | "subagent_status" | "subagent_stop"
    )
}

pub(super) fn render(
    row: &ToolRow,
    id: &str,
    conversation_id: &str,
    now_ms: i64,
    cx: &App,
) -> SubagentParts {
    let agents = live_agents(conversation_id, cx);
    let streaming = row.status == ToolStatus::Drafting;
    let view = (!streaming).then(|| subagent_view(row)).flatten();
    let (primary, chips) = view.as_ref().map(subagent_chips).unwrap_or_default();
    let chips = chips
        .into_iter()
        .map(|c| Chip::new(c.text).tone(chip_tone(c.tone)))
        .collect();
    let mut sections = Vec::new();
    match row.name.as_str() {
        "subagent_status" => {
            if let Some(SubagentView::Status {
                name,
                rows,
                header,
                body,
            }) = &view
            {
                let structured = row
                    .result_preview
                    .get("details")
                    .and_then(|d| d.get("agents"))
                    .is_some();
                let items = status_entities(rows, structured, now_ms);
                let text_only = items.is_empty()
                    && header.is_some()
                    && (name.is_none() || parse_status_listing(header.as_deref(), None).is_empty());
                if text_only {
                    sections.push(
                        section()
                            .text_role(TextRole::Ui)
                            .text_color(cx.theme().colors.text.muted)
                            .child(slots::text(header.clone().unwrap_or_default(), cx))
                            .into_any_element(),
                    );
                    if let Some(body) = body {
                        sections.push(
                            section()
                                .child(
                                    OutputBlock::new(
                                        ElementId::Name(format!("{id}:status-body").into()),
                                        body.clone(),
                                    )
                                    .language(Some("markdown"))
                                    .selectable(cx),
                                )
                                .into_any_element(),
                        );
                    }
                } else if !items.is_empty() {
                    sections.extend(entity_rows(id, &items, &agents, false, cx));
                } else if row.status == ToolStatus::Completed {
                    sections.push(super::card::note("No sub-agents yet.", cx));
                }
            }
        }
        _ => {
            let (items, context) = argument_entities(row);
            let items = if streaming || row.status == ToolStatus::Pending {
                items
            } else {
                enrich_entities(row, items)
            };
            if let Some(context) = context {
                sections.push(context_section(&context, cx));
            }
            sections.extend(entity_rows(id, &items, &agents, streaming, cx));
        }
    }
    SubagentParts {
        sections,
        primary,
        chips,
    }
}

fn context_section(context: &str, cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    div()
        .px_3()
        .py_2()
        .text_role(TextRole::Ui)
        .text_color(c.text.muted)
        .text_ellipsis()
        .line_clamp(3)
        .child(
            gpui::StyledText::new(format!("Shared context · {context}")).with_highlights([(
                0.."Shared context".len(),
                gpui::HighlightStyle {
                    color: Some(c.text.default),
                    ..Default::default()
                },
            )]),
        )
        .into_any_element()
}

fn entity_rows(
    id: &str,
    items: &[EntityItem],
    agents: &[SubagentRef],
    streaming: bool,
    cx: &App,
) -> Vec<AnyElement> {
    items
        .iter()
        .map(|item| {
            let agent = item
                .agent_name
                .as_deref()
                .filter(|n| !n.is_empty())
                .and_then(|n| find_subagent(agents, n));
            entity_row(id, item, agent, streaming, cx)
        })
        .collect()
}

fn entity_row(
    id: &str,
    item: &EntityItem,
    agent: Option<&SubagentRef>,
    streaming: bool,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let status = agent
        .map(|a| a.state.status())
        .or_else(|| item.status.clone());
    let title = item.title.clone().filter(|t| !t.is_empty());
    let row_id = |part: &str| ElementId::Name(format!("{id}:entity:{}:{part}", item.key).into());
    let dot: AnyElement = match &status {
        // A static dot, never a spinner: agent rows can stay running for
        // minutes. The tone carries the state; the tooltip names it.
        Some(status) => div()
            .id(row_id("dot"))
            .role(gpui::Role::Image)
            .aria_label(format!(
                "{}: {}",
                title.as_deref().unwrap_or("Item"),
                status.label
            ))
            .size(rems(0.75))
            .flex()
            .items_center()
            .justify_center()
            .cursor_default()
            .tooltip(Tooltip::text(status.label.clone()))
            .child(StatusDot::new(chip_tone(status.tone)))
            .into_any_element(),
        None if streaming || item.title.is_none() => div()
            .size(rems(0.75))
            .flex()
            .items_center()
            .justify_center()
            .child(bar(rems(0.5), rems(0.5), cx).rounded_full())
            .into_any_element(),
        None => div().size(rems(0.75)).into_any_element(),
    };
    let slot = |text: Option<String>, width: f32, color: gpui::Hsla| -> AnyElement {
        match text {
            Some(text) if !text.is_empty() => div()
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(text)
                .into_any_element(),
            _ => bar(rems(width), rems(0.6), cx).into_any_element(),
        }
    };
    let show_detail = item.detail.is_some() || item.title.is_none();
    let open = agent.map(|agent| {
        let child = agent.id.clone();
        let name: SharedString = format!("Open {}", title.as_deref().unwrap_or("item")).into();
        ButtonLike::new(row_id("open"), name)
            .style(ButtonStyle::Tinted(Tone::Brand))
            .size(ControlSize::Compact)
            .on_click(move |_, _, cx| open_conversation(child.clone(), cx))
            .child(div().text_role(TextRole::Caption).child("Open"))
    });
    let body = item.outcome.clone().or_else(|| item.body.clone());
    let header = h_flex()
        .min_w_0()
        .gap_2()
        .text_role(TextRole::Ui)
        .child(dot)
        .child(slot(title.clone(), 8., c.text.default))
        .when(show_detail, |el| {
            el.child(slot(item.detail.clone(), 3.5, c.text.muted))
        })
        .when(item.follow_up, |el| {
            el.child(
                div()
                    .id(row_id("follow-up"))
                    .role(gpui::Role::Image)
                    .aria_label("Follow-up to existing subagent")
                    .flex_none()
                    .cursor_default()
                    .tooltip(Tooltip::text("Follow-up to existing subagent"))
                    .child(
                        Icon::new(IconName::ListEnd)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    ),
            )
        })
        .when_some(open, |el, open| {
            el.child(div().ml_auto().flex_none().child(open))
        });
    v_flex()
        .id(row_id("row"))
        .min_w_0()
        .gap_0p5()
        .px_3()
        .py_2()
        .child(header)
        .when(body.is_some() || streaming, |el| {
            el.child(
                div()
                    .pl_5()
                    .min_w_0()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .text_ellipsis()
                    .line_clamp(2)
                    .child(match body {
                        Some(body) => slots::text(clamp(&body, 2), cx),
                        None => bar(gpui::relative(0.75), rems(0.6), cx).into_any_element(),
                    }),
            )
        })
        .into_any_element()
}

/// The first `lines` lines of `text`; gpui's `line_clamp` does not count the
/// line breaks of a single text run.
fn clamp(text: &str, lines: usize) -> String {
    let mut it = text.lines();
    let mut out: Vec<&str> = it.by_ref().take(lines).collect();
    if it.next().is_some() {
        out.push("…");
    }
    out.join("\n")
}
