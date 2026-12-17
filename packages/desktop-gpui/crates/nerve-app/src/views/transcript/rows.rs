//! One renderer per row kind. Kinds owned by later work packages render a
//! plain placeholder with the row's content.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, Styled, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::{CONTENT_INSET, radius};

use super::cache::RowState;
use crate::transcript::ToolStatus;
use crate::transcript::rows::{CompactionState, Row, RowKind, RunStatusKind, ToolRow};

/// The row inside the transcript column, with an element id from its key (never
/// from the list index) so element state follows the row.
pub fn render_row(row: &Row, ix: usize, state: &mut RowState, cx: &mut App) -> AnyElement {
    let top = if ix == 0 { rems(1.) } else { rems(0.25) };
    let body = match &row.kind {
        RowKind::User { text, .. } => user(text, cx),
        RowKind::Text {
            text, streaming, ..
        } => state.markdown(row.version, text, *streaming).render(cx),
        RowKind::ThinkingGroup {
            parts, streaming, ..
        } => {
            let doc = state.markdown(row.version, &parts.join("\n\n"), *streaming);
            thinking(doc.render(cx), *streaming, cx)
        }
        RowKind::Tool(tool) => tool_row(tool, cx),
        RowKind::Fold(fold) => notice(
            &format!("{} tool calls", fold.calls.len()),
            Tone::Neutral,
            IconName::FileText,
            cx,
        ),
        RowKind::Compaction(state) => match state {
            CompactionState::Completed { .. } => notice(
                "Earlier messages were summarized.",
                Tone::Neutral,
                IconName::FileText,
                cx,
            ),
            CompactionState::Running => notice(
                "Summarizing earlier messages…",
                Tone::Neutral,
                IconName::FileText,
                cx,
            ),
            CompactionState::Failed { message } => {
                notice(message, Tone::Destructive, IconName::CircleAlert, cx)
            }
        },
        RowKind::RunStatus(status) => {
            let (fallback, tone) = match status.kind {
                RunStatusKind::Failed => ("The model returned an error.", Tone::Destructive),
                RunStatusKind::RetryExhausted => ("Retries exhausted.", Tone::Destructive),
                RunStatusKind::Retrying => ("Retrying…", Tone::Neutral),
                RunStatusKind::Interrupted => ("The run was interrupted.", Tone::Neutral),
            };
            let icon = if tone == Tone::Destructive {
                IconName::CircleAlert
            } else {
                IconName::FileText
            };
            notice(
                status.message.as_deref().unwrap_or(fallback),
                tone,
                icon,
                cx,
            )
        }
        RowKind::Task(task) => notice(&task.text, Tone::Neutral, IconName::FileText, cx),
        RowKind::System(system) => notice(&system.text, Tone::Neutral, IconName::FileText, cx),
        RowKind::ToolError(message) => {
            notice(message, Tone::Destructive, IconName::CircleAlert, cx)
        }
        RowKind::Activity(activity) => {
            notice(&activity.label, Tone::Neutral, IconName::FileText, cx)
        }
    };
    div()
        .id(ElementId::Name(row.key.id_string().into()))
        .w_full()
        .px(CONTENT_INSET)
        .pt(top)
        .pb(rems(0.25))
        .child(body)
        .into_any_element()
}

fn user(text: &str, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    div()
        .flex()
        .justify_end()
        .pt_2()
        .child(
            div()
                .max_w(gpui::relative(0.75))
                .px_2p5()
                .py_1p5()
                .rounded(radius::LG)
                .bg(c.element.background)
                .text_role(TextRole::Body)
                .text_color(c.text.default)
                .child(text.to_string()),
        )
        .into_any_element()
}

fn thinking(text: AnyElement, streaming: bool, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    h_flex()
        .items_start()
        .gap_2()
        .text_role(TextRole::Ui)
        .text_color(c.text.muted)
        .child(div().pt_0p5().child(if streaming {
            Spinner::new().into_any_element()
        } else {
            Icon::new(IconName::Lightbulb)
                .size(IconSize::Small)
                .into_any_element()
        }))
        .child(div().flex_1().min_w_0().line_clamp(4).child(text))
        .into_any_element()
}

fn tool_row(tool: &ToolRow, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let status = tool.status;
    let pending = matches!(
        status,
        ToolStatus::AwaitingApproval | ToolStatus::AwaitingInput
    );
    let warning = cx.theme().colors.warning;
    h_flex()
        .gap_2()
        .h(rems(1.625))
        .pl_2()
        .pr_1()
        .rounded(radius::LG)
        .border_1()
        .border_color(if pending {
            warning.border
        } else {
            c.border.default
        })
        .when(pending, |el| el.bg(warning.background))
        .text_role(TextRole::Ui)
        .child(tool_glyph(status))
        .child(
            div()
                .flex_none()
                .text_color(c.text.default)
                .child(tool.name.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_role(TextRole::Code)
                .text_color(c.text.muted)
                .child(tool.summary()),
        )
        .when(status == ToolStatus::AwaitingApproval, |el| {
            el.child(Badge::new("Needs approval").tone(Tone::Warning))
        })
        .when(status == ToolStatus::AwaitingInput, |el| {
            el.child(Badge::new("Needs input").tone(Tone::Warning))
        })
        .into_any_element()
}

/// Long notices (task output) show at most this many lines until WP5 adds expansion.
const NOTICE_MAX_LINES: usize = 8;

fn notice(text: &str, tone: Tone, icon: IconName, cx: &mut App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let error = tone == Tone::Destructive;
    let status = cx.theme().status(tone);
    h_flex()
        .items_start()
        .gap_2()
        .px_2p5()
        .py_1p5()
        .rounded(radius::LG)
        .border_1()
        .border_color(if error {
            status.border
        } else {
            c.border.variant
        })
        .bg(status.background)
        .text_role(TextRole::Ui)
        .text_color(if error { status.fg } else { c.text.muted })
        .child(Icon::new(icon).size(IconSize::Small).color(status.fg))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_clamp(NOTICE_MAX_LINES)
                .child(clamp_lines(text)),
        )
        .into_any_element()
}

/// The first [`NOTICE_MAX_LINES`] lines of `text`; gpui's `line_clamp` does not
/// count the line breaks of a single text run.
fn clamp_lines(text: &str) -> String {
    let mut lines = text.lines();
    let mut out: Vec<&str> = lines.by_ref().take(NOTICE_MAX_LINES).collect();
    if lines.next().is_some() {
        out.push("…");
    }
    out.join("\n")
}

fn tool_glyph(status: ToolStatus) -> AnyElement {
    let icon = |name, color: TextColor| {
        Icon::new(name)
            .size(IconSize::Small)
            .color(color)
            .into_any_element()
    };
    match status {
        ToolStatus::Drafting | ToolStatus::Pending | ToolStatus::Running => {
            Spinner::new().color(Tone::Info).into_any_element()
        }
        ToolStatus::AwaitingApproval => icon(IconName::Shield, Tone::Warning.into()),
        ToolStatus::AwaitingInput => icon(IconName::Bell, Tone::Warning.into()),
        ToolStatus::Completed => icon(IconName::Check, Tone::Success.into()),
        ToolStatus::Failed => icon(IconName::X, Tone::Destructive.into()),
        ToolStatus::Denied | ToolStatus::Cancelled => icon(IconName::X, TextColor::Muted),
    }
}
