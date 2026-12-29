//! The quick_script card body (`QuickScriptToolView.svelte`): the planned
//! operations until the script runs, then its SDK calls (live while it
//! runs, newest in view), what it created, the files it wrote, and its
//! output or failure. Edit calls expand to their per-file diff.
//!
//! The script itself is the card's persistent argument section.

use std::collections::HashSet;

use gpui::{
    AnyElement, App, ElementId, EntityId, Global, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nerve_ui::prelude::*;

use super::super::select::slots;
use super::artifacts;
use super::card::{caption, note, section};
use super::output::OutputBlock;
use super::presentation::chips::format_duration;
use super::presentation::quick_script::{
    CallEdit, RUNNING, ScriptBody, ScriptEnd, SummaryPart, edit_stat_label, edit_stat_parts,
    script_body, split_edit_diff, summary_parts,
};
use super::presentation::view::{Artifact, HostCall, QuickScriptView};
use crate::transcript::ToolStatus;

/// Edit rows whose diff is open, by `{card}:{call index}`.
#[derive(Default)]
struct OpenEdits(HashSet<String>);

impl Global for OpenEdits {}

fn edit_open(key: &str, cx: &App) -> bool {
    cx.try_global::<OpenEdits>()
        .is_some_and(|open| open.0.contains(key))
}

fn toggle_edit(key: &str, cx: &mut App) {
    let open = &mut cx.default_global::<OpenEdits>().0;
    if !open.remove(key) {
        open.insert(key.to_string());
    }
}

/// The body's sheet sections; empty when the call has nothing to show yet.
/// `view_id` is re-rendered when an edit row toggles.
pub fn render(
    id: &str,
    view: &QuickScriptView,
    status: ToolStatus,
    expanded: bool,
    view_id: EntityId,
    cx: &App,
) -> Vec<AnyElement> {
    let Some(body) = script_body(view, status, expanded) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !body.planned.is_empty() {
        out.push(planned(id, &body.planned, cx));
    }
    if !body.calls.is_empty() {
        out.push(calls(id, &body, &view.artifacts, view_id, cx));
    }
    if !body.created.is_empty() {
        out.push(labelled_line(
            "Created",
            div()
                .min_w_0()
                .text_color(cx.theme().colors.text.default)
                .child(body.created.join(", "))
                .into_any_element(),
            cx,
        ));
    }
    if !body.unnamed_artifacts.is_empty() {
        let links = body.unnamed_artifacts.iter().map(|ix| {
            artifacts::link(
                ElementId::Name(format!("{id}:file:{ix}").into()),
                &view.artifacts[*ix],
                cx,
            )
        });
        out.push(labelled_line(
            "Files",
            h_flex()
                .flex_wrap()
                .gap_x_2()
                .children(links)
                .into_any_element(),
            cx,
        ));
    }
    match body.end {
        ScriptEnd::Output(text) => out.push(
            section()
                .id(ElementId::Name(format!("{id}:script-output").into()))
                .role(gpui::Role::Group)
                .aria_label("Script output")
                .child(caption("Output", cx))
                .child(
                    OutputBlock::new(ElementId::Name(format!("{id}:qs-output").into()), text)
                        .expanded(expanded)
                        .selectable(cx),
                )
                .into_any_element(),
        ),
        ScriptEnd::Failure(text) => out.push(
            section()
                .text_role(TextRole::Ui)
                .text_color(cx.theme().status(Tone::Destructive).fg)
                .child(slots::text(text, cx))
                .into_any_element(),
        ),
        ScriptEnd::NoOutput => out.push(note("No output.", cx)),
        ScriptEnd::Nothing => {}
    }
    out
}

/// `Created SCRUM-6` / `Files artifact:a.png`: a muted label and its values.
fn labelled_line(label: &'static str, value: AnyElement, cx: &App) -> AnyElement {
    h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_baseline()
        .gap_x_2()
        .px_2p5()
        .py_1()
        .text_role(TextRole::Ui)
        .text_color(cx.theme().colors.text.muted)
        .child(label)
        .child(value)
        .into_any_element()
}

fn planned(id: &str, lines: &[String], cx: &App) -> AnyElement {
    let fg = cx.theme().colors.text.default;
    v_flex()
        .id(ElementId::Name(format!("{id}:operations").into()))
        .role(gpui::Role::List)
        .aria_label("Operations")
        .w_full()
        .min_w_0()
        .py_1()
        .children(lines.iter().enumerate().map(|(ix, line)| {
            div()
                .id(ElementId::Name(format!("{id}:operation:{ix}").into()))
                .w_full()
                .min_w_0()
                .px_2p5()
                .py_0p5()
                .truncate()
                .font_mono()
                .text_role(TextRole::Ui)
                .text_color(fg)
                .tooltip(Tooltip::text(line.clone()))
                .child(slots::line(ix, line.clone(), false, cx))
        }))
        .into_any_element()
}

/// A muted `+N earlier` / `+N more` line.
fn count_line(text: String, cx: &App) -> AnyElement {
    div()
        .px_2p5()
        .py_0p5()
        .text_role(TextRole::Caption)
        .text_color(cx.theme().colors.text.muted)
        .child(text)
        .into_any_element()
}

fn calls(
    id: &str,
    body: &ScriptBody,
    artifacts: &[Artifact],
    view_id: EntityId,
    cx: &App,
) -> AnyElement {
    v_flex()
        .id(ElementId::Name(format!("{id}:sdk-calls").into()))
        .role(gpui::Role::List)
        .aria_label("SDK calls")
        .w_full()
        .min_w_0()
        .py_1()
        .when(body.first_shown > 0, |el| {
            el.child(count_line(format!("+{} earlier", body.first_shown), cx))
        })
        .children(
            body.calls.iter().enumerate().map(|(ix, call)| {
                call_row(id, body.first_shown + ix, call, artifacts, view_id, cx)
            }),
        )
        .when(body.more > 0, |el| {
            el.child(count_line(format!("+{} more", body.more), cx))
        })
        .into_any_element()
}

/// The call's outcome glyph, named for assistive technology.
fn outcome_icon(id: ElementId, outcome: &str) -> AnyElement {
    let (glyph, label): (AnyElement, &str) = match outcome {
        RUNNING => (
            Spinner::new().size(IconSize::Medium).into_any_element(),
            "Running",
        ),
        outcome => {
            let (icon, tone, label) = match outcome {
                "completed" => (IconName::CircleCheck, Tone::Success, "Completed"),
                "denied" => (IconName::ShieldAlert, Tone::Warning, "Denied"),
                _ => (IconName::CircleX, Tone::Destructive, "Failed"),
            };
            (
                Icon::new(icon)
                    .size(IconSize::Medium)
                    .color(TextColor::Status(tone))
                    .into_any_element(),
                label,
            )
        }
    };
    div()
        .id(id)
        .role(gpui::Role::Image)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .child(glyph)
        .into_any_element()
}

fn call_row(
    id: &str,
    index: usize,
    call: &HostCall,
    artifacts: &[Artifact],
    view_id: EntityId,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let running = call.outcome == RUNNING;
    let key = |part: &str| ElementId::Name(format!("{id}:call:{index}:{part}").into());
    let tooltip = (!running)
        .then(|| {
            [
                (!call.targets.is_empty()).then(|| call.targets.join(", ")),
                call.error.clone(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" — ")
        })
        .filter(|t| !t.is_empty());

    // Settled and running calls show their summary (artifact handles as
    // links); failed and denied ones their error.
    let summary: AnyElement = if running || call.outcome == "completed" {
        let parts = summary_parts(call.summary.as_deref().unwrap_or(""), artifacts);
        h_flex()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_color(c.text.muted)
            .children(parts.into_iter().enumerate().map(|(p, part)| match part {
                SummaryPart::Text(text) => {
                    div().min_w_0().truncate().child(text).into_any_element()
                }
                SummaryPart::Artifact(ix) => {
                    artifacts::link(key(&format!("artifact{p}")), &artifacts[ix], cx)
                }
            }))
            .into_any_element()
    } else {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(c.text.muted)
            .child(slots::text(
                call.error
                    .clone()
                    .or_else(|| call.summary.clone())
                    .unwrap_or_default(),
                cx,
            ))
            .into_any_element()
    };

    let edit_key = format!("{id}:{index}");
    let open = call.edit.is_some() && edit_open(&edit_key, cx);
    let line = h_flex()
        .id(key("line"))
        .w_full()
        .min_w_0()
        .items_center()
        .gap_2()
        .when_some(tooltip, |el, text| el.tooltip(Tooltip::text(text)))
        .child(outcome_icon(key("outcome"), &call.outcome))
        .child(
            div()
                .flex_none()
                .font_mono()
                .text_color(c.text.default)
                .child(call.method.clone()),
        )
        .child(summary)
        .when_some(call.edit.as_ref(), |el, edit| {
            el.child(edit_toggle(
                key("edit"),
                edit,
                open,
                edit_key.clone(),
                view_id,
                cx,
            ))
        })
        .when(!running, |el| {
            el.when_some(call.duration_ms, |el, ms| {
                el.child(
                    div()
                        .flex_none()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(format_duration(ms)),
                )
            })
        });
    v_flex()
        .w_full()
        .min_w_0()
        .px_2p5()
        .py_0p5()
        .text_role(TextRole::Ui)
        .child(line)
        .when_some(call.edit.as_ref().filter(|_| open), |el, edit| {
            el.child(edit_diff(id, index, edit, artifacts, cx))
        })
        .into_any_element()
}

/// The edit statistic as a disclosure: `2 files +3 −2 ›`.
fn edit_toggle(
    id: ElementId,
    edit: &CallEdit,
    open: bool,
    key: String,
    view_id: EntityId,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let stat = edit_stat_parts(edit);
    let label = format!(
        "{} diff: {}",
        if open { "Hide" } else { "Show" },
        edit_stat_label(edit)
    );
    let hover = c.text.default;
    h_flex()
        .id(id)
        .role(gpui::Role::Button)
        .aria_label(SharedString::from(label))
        .tab_index(0)
        .flex_none()
        .items_center()
        .gap_1p5()
        .rounded_sm()
        .cursor_pointer()
        .text_role(TextRole::Caption)
        .text_color(c.text.muted)
        .hover(move |st| st.text_color(hover))
        .focus_visible({
            let focus = c.border.focused;
            move |st| st.border_1().border_color(focus)
        })
        .tooltip(Tooltip::text(if open { "Hide diff" } else { "Show diff" }))
        .on_click(move |_, _, cx| {
            toggle_edit(&key, cx);
            cx.notify(view_id);
        })
        .child(div().child(stat.files))
        .child(
            div()
                .text_color(cx.theme().status(Tone::Success).fg)
                .child(stat.added),
        )
        .child(
            div()
                .text_color(cx.theme().status(Tone::Destructive).fg)
                .child(stat.removed),
        )
        .when(stat.dry_run, |el| {
            el.child(
                div()
                    .text_color(cx.theme().status(Tone::Info).fg)
                    .child("dry run"),
            )
        })
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(IconSize::XSmall),
        )
        .into_any_element()
}

/// Per-file diffs of an open edit row, and where the full diff is when the
/// stored one was cut.
fn edit_diff(
    id: &str,
    index: usize,
    edit: &CallEdit,
    artifacts: &[Artifact],
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let (files, cut) = split_edit_diff(&edit.diff);
    let diff_artifact = edit
        .diff_file
        .as_ref()
        .and_then(|handle| artifacts.iter().find(|a| &a.handle == handle));
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .pt_1()
        .pb_0p5()
        // Under the method, past the outcome icon (`pl-5.5`).
        .pl(gpui::rems(1.375))
        .children(files.into_iter().enumerate().map(|(f, file)| {
            v_flex()
                .gap_1()
                .when(!file.path.is_empty(), |el| {
                    el.child(
                        div()
                            .font_mono()
                            .text_color(c.text.muted)
                            .child(slots::text(file.path.clone(), cx)),
                    )
                })
                .when(!file.diff.is_empty(), |el| {
                    el.child(
                        OutputBlock::new(
                            ElementId::Name(format!("{id}:call:{index}:diff:{f}").into()),
                            file.diff.clone(),
                        )
                        .diff()
                        .expanded(true)
                        .selectable(cx),
                    )
                })
        }))
        .when(cut, |el| {
            el.child(
                h_flex()
                    .flex_wrap()
                    .gap_x_1()
                    .text_color(c.text.muted)
                    .child(if edit.diff_file.is_some() {
                        "Diff cut; full diff:"
                    } else {
                        "Diff cut"
                    })
                    .when_some(edit.diff_file.as_ref(), |el, handle| {
                        el.child(match diff_artifact {
                            Some(artifact) => artifacts::link(
                                ElementId::Name(format!("{id}:call:{index}:full-diff").into()),
                                artifact,
                                cx,
                            ),
                            None => div().font_mono().child(handle.clone()).into_any_element(),
                        })
                    }),
            )
        })
        .into_any_element()
}
