//! The "See Details" dialog (`ToolCallDetailsDialog.svelte`): the status,
//! the command of bash and python calls, the error, then tabs for what the
//! agent received, the arguments and the stored result, each with Wrap and
//! Copy. Details come from `toolCall.getDetails`, fetched when it opens.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, ClipboardItem, Context, ElementId, FocusHandle, Focusable,
    IntoElement, ParentElement, Render, SharedString, Styled, Task, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{
    ToolCallGetDetailsResult, ToolCallGetDetailsResultAgentProjectionItem as Projection,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::card::StatusGlyph;
use super::card::render_chip;
use super::presentation::activity::parse_ms;
use super::presentation::chips::{format_byte_size, format_duration};
use super::presentation::{ToolPresentation, ToolView};
use super::{card_chip, chip_tone, glyph_spec};
use crate::store::DaemonAccess;
use crate::transcript::rows::ToolRow;

/// Commands longer than this clamp to three lines until "Show all".
const COMMAND_CLAMP_CHARS: usize = 300;
const COMMAND_CLAMP_LINES: usize = 3;
const COPIED_FOR: Duration = Duration::from_millis(1600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    AgentPreview,
    Arguments,
    RawResult,
}

impl Tab {
    fn id(self) -> &'static str {
        match self {
            Tab::AgentPreview => "agent-preview",
            Tab::Arguments => "arguments",
            Tab::RawResult => "raw-result",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tab::AgentPreview => "Agent preview",
            Tab::Arguments => "Arguments",
            Tab::RawResult => "Raw result",
        }
    }
}

enum Load {
    Loading,
    Failed(String),
    Ready(Box<ToolCallGetDetailsResult>),
}

pub struct ToolDetails {
    focus: FocusHandle,
    conversation_id: String,
    /// The conversation's working directory (the description of commands).
    cwd: SharedString,
    row: ToolRow,
    pres: Rc<ToolPresentation>,
    load: Load,
    tab: Option<Tab>,
    wrap: bool,
    command_expanded: bool,
    copied: Option<&'static str>,
    _fetch: Option<Task<()>>,
    _copied_reset: Option<Task<()>>,
}

impl ToolDetails {
    /// Opens the dialog for `row` and starts fetching its details.
    pub fn open(
        conversation_id: String,
        cwd: SharedString,
        row: ToolRow,
        pres: Rc<ToolPresentation>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| {
            let mut this = Self {
                focus: cx.focus_handle(),
                conversation_id,
                cwd,
                row,
                pres,
                load: Load::Loading,
                tab: None,
                wrap: true,
                command_expanded: false,
                copied: None,
                _fetch: None,
                _copied_reset: None,
            };
            this.fetch(cx);
            this
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        self.load = Load::Loading;
        let (Some(access), Some(tool_call_id)) = (
            cx.try_global::<DaemonAccess>().cloned(),
            self.row.record_id.clone(),
        ) else {
            self.load = Load::Failed("This tool call has no stored record yet.".into());
            return;
        };
        let request = access.tool_call_details(self.conversation_id.clone(), tool_call_id);
        self._fetch = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            this.update(cx, |this, cx| {
                this.load = match result {
                    Ok(details) => Load::Ready(Box::new(details)),
                    Err(e) => Load::Failed(format!("Could not load the tool call details: {e}")),
                };
                cx.notify();
            })
            .ok();
        }));
    }

    fn copy(&mut self, key: &'static str, text: String, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(key);
        self._copied_reset = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// The command block of script-like tools: label and text.
    fn command(&self) -> Option<(&'static str, String)> {
        match &self.pres.view {
            ToolView::Bash(view) => Some(("Command", view.command.clone().unwrap_or_default())),
            ToolView::Python(view) => Some(("Code", view.code.clone().unwrap_or_default())),
            _ => None,
        }
        .filter(|(_, text)| !text.is_empty())
    }

    fn tabs(&self, details: &ToolCallGetDetailsResult) -> Vec<Tab> {
        let mut tabs = Vec::new();
        if !details.agent_projection.is_empty() {
            tabs.push(Tab::AgentPreview);
        }
        if !self.row.arguments.is_empty() {
            tabs.push(Tab::Arguments);
        }
        tabs.push(Tab::RawResult);
        tabs
    }

    fn pane_text(&self, tab: Tab, details: &ToolCallGetDetailsResult) -> String {
        match tab {
            Tab::AgentPreview => agent_preview_text(&details.agent_projection),
            Tab::Arguments => serde_json::to_string_pretty(&self.row.arguments).unwrap_or_default(),
            Tab::RawResult => serde_json::to_string_pretty(&details.result).unwrap_or_default(),
        }
    }

    /// `duration · N lines · age` (`footerMeta`).
    fn footer_meta(&self) -> String {
        let (started, ended) = (
            parse_ms(self.row.started_at.as_deref()),
            parse_ms(self.row.finished_at.as_deref()),
        );
        let duration = match (started, ended) {
            (Some(a), Some(b)) if b >= a => Some(format_duration((b - a) as f64)),
            _ => None,
        };
        let lines = match &self.pres.view {
            ToolView::Bash(v) if v.output_line_count > 0 => Some(v.output_line_count),
            ToolView::Python(v) if v.output_line_count > 0 => Some(v.output_line_count),
            _ => None,
        }
        .map(|n| format!("{n} {}", if n == 1 { "line" } else { "lines" }));
        let age = self
            .row
            .finished_at
            .as_deref()
            .or(self.row.started_at.as_deref())
            .map(crate::conversation_list::relative_time)
            .filter(|t| !t.is_empty())
            .map(|t| {
                if t == "now" {
                    "just now".to_string()
                } else {
                    format!("{t} ago")
                }
            });
        [duration, lines, age]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Card chips the footer text and title badge do not already say
    /// (truncated, saved files, cwd…): no exit, duration or line counts.
    fn extra_chips(&self, badge: &str, cx: &App) -> Vec<AnyElement> {
        let is_count = |t: &str| {
            t.strip_suffix(" lines")
                .or_else(|| t.strip_suffix(" line"))
                .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == ','))
        };
        // `840ms`, `4.2s`, `1m` (`/^\d[\d.]*\s?(ms|s|m|h)\b/`).
        let is_duration = |t: &str| {
            let number = t.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let unit = &t[number.len()..];
            number.starts_with(|c: char| c.is_ascii_digit())
                && number
                    .trim_end()
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '.')
                && ["ms", "s", "m", "h"].contains(&unit)
        };
        self.pres
            .chips
            .iter()
            .filter(|chip| {
                let t = chip.text.as_str();
                t != badge && !t.starts_with("exit ") && !is_count(t) && !is_duration(t)
            })
            .cloned()
            .enumerate()
            .map(|(ix, chip)| {
                render_chip(
                    ElementId::NamedInteger("details-chip".into(), ix as u64),
                    card_chip(chip),
                    cx,
                )
            })
            .collect()
    }

    /// What "Copy result" copies (`resultText`): process output, else the
    /// text the agent received. `None` until the details load.
    fn result_text(&self) -> Option<String> {
        let Load::Ready(details) = &self.load else {
            return None;
        };
        let text = match &self.pres.view {
            ToolView::Bash(v) => v.output.clone(),
            ToolView::Python(v) => v.output.clone(),
            _ => agent_preview_text(&details.agent_projection),
        };
        (!text.is_empty()).then_some(text)
    }

    /// `exit N` for processes, else the outcome in the call's tone.
    fn status_badge(&self) -> (String, Tone) {
        let exit = match &self.pres.view {
            ToolView::Bash(view) => view.exit_code,
            ToolView::Python(view) => view.exit_code,
            _ => None,
        };
        match exit {
            Some(code) => (
                format!("exit {code}"),
                if code == 0 {
                    Tone::Success
                } else {
                    Tone::Destructive
                },
            ),
            None => (
                format!("{:?}", self.row.status).to_lowercase(),
                chip_tone(self.pres.status.tone),
            ),
        }
    }
}

/// The text blocks the agent received, joined (`agentPreviewText`).
pub fn agent_preview_text(items: &[Projection]) -> String {
    items
        .iter()
        .filter_map(|item| match item {
            Projection::Text { text, .. } => Some(text.as_str()),
            Projection::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

impl Focusable for ToolDetails {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ToolDetails {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        // Commands show where they ran; other calls their argument.
        let description: SharedString = match (self.command(), &self.pres.primary) {
            (None, Some(primary)) => first_line(&primary.text).into(),
            _ => first_line(&self.cwd).into(),
        };
        let (badge, badge_tone) = self.status_badge();
        // Status beside the title, as on the web; Copy result once loaded.
        let result_text = self.result_text();
        let copied_result = self.copied == Some("result");
        let mut shell = DialogShell::new("tool-details", &self.focus, self.pres.name.clone())
            .size(DialogSize::Wide)
            .leading(StatusGlyph::new("details-glyph", glyph_spec(&self.pres)))
            .title_adornment(Badge::new(badge).tone(badge_tone))
            .when(!description.is_empty(), |d| d.description(description))
            .when_some(result_text, |d, text| {
                d.header_action(copy_button(
                    "details-copy-result",
                    copied_result,
                    "Copy result",
                    cx.listener(move |this, _, _, cx| this.copy("result", text.clone(), cx)),
                ))
            });
        let body: AnyElement = match &self.load {
            Load::Loading => v_flex()
                .gap_3()
                .child(
                    h_flex()
                        .min_h(rems(10.))
                        .justify_center()
                        .text_role(TextRole::Ui)
                        .text_color(c.text.muted)
                        .child("Loading tool details…"),
                )
                .into_any_element(),
            Load::Failed(error) => v_flex()
                .gap_3()
                .child(
                    div()
                        .text_role(TextRole::Ui)
                        .text_color(c.destructive.fg)
                        .child(error.clone()),
                )
                .child(
                    Button::new("details-retry", "Retry")
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fetch(cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
            Load::Ready(details) => {
                let details = details.as_ref();
                let tabs = self.tabs(details);
                let tab = self.tab.filter(|t| tabs.contains(t)).unwrap_or(tabs[0]);
                let pane = self.pane_text(tab, details);
                let copied = self.copied;
                let mut col = v_flex().gap_3();
                if let Some((label, text)) = self.command() {
                    let long = text.lines().count() > COMMAND_CLAMP_LINES
                        || text.len() > COMMAND_CLAMP_CHARS;
                    let shown = if long && !self.command_expanded {
                        text.lines()
                            .take(COMMAND_CLAMP_LINES)
                            .collect::<Vec<_>>()
                            .join("\n")
                            + "…"
                    } else {
                        text.clone()
                    };
                    let expanded = self.command_expanded;
                    col = col.child(
                        v_flex()
                            .gap_1p5()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(GroupLabel::new(label))
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .when(long, |el| {
                                                el.child(
                                                    Button::new(
                                                        "details-command-toggle",
                                                        if expanded {
                                                            "Show less"
                                                        } else {
                                                            "Show all"
                                                        },
                                                    )
                                                    .size(ControlSize::Small)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.command_expanded =
                                                            !this.command_expanded;
                                                        cx.notify();
                                                    })),
                                                )
                                            })
                                            .child(copy_button(
                                                "details-copy-command",
                                                copied == Some("command"),
                                                &format!("Copy {}", label.to_lowercase()),
                                                cx.listener(move |this, _, _, cx| {
                                                    this.copy("command", text.clone(), cx)
                                                }),
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .rounded(radius::MD)
                                    .border_1()
                                    .border_color(c.border.default)
                                    .bg(c.surface.well)
                                    .px_2p5()
                                    .py_2()
                                    .text_role(TextRole::Code)
                                    .child(shown),
                            ),
                    );
                }
                if let Some(error) = &self.pres.error {
                    let tone = cx.theme().status(Tone::Destructive);
                    col = col.child(
                        div()
                            .rounded(radius::MD)
                            .border_1()
                            .border_color(tone.border)
                            .bg(tone.background)
                            .px_2p5()
                            .py_2()
                            .text_role(TextRole::Ui)
                            .text_color(tone.fg)
                            .child(error.clone()),
                    );
                }
                let wrap = self.wrap;
                let pane_copy = pane.clone();
                let tab_bar = h_flex()
                    .bg(c.surface.chrome_track)
                    .border_b_1()
                    .border_color(c.border.default)
                    .pr_1p5()
                    .child(
                        div().flex_1().p_1().child(
                            SegmentedControl::new("details-tabs", "Tool details section")
                                .options(tabs.iter().map(|&t| {
                                    let label = match t {
                                        Tab::RawResult => format!(
                                            "{}  {}",
                                            t.label(),
                                            format_byte_size(
                                                self.pane_text(t, details).len() as f64
                                            )
                                        ),
                                        _ => t.label().to_string(),
                                    };
                                    SegmentOption::new(t.id(), label)
                                }))
                                .selected(Some(tab.id()))
                                .size(ControlSize::Small)
                                .on_select({
                                    let this = cx.weak_entity();
                                    let tabs = tabs.clone();
                                    move |id, _, cx| {
                                        let picked =
                                            tabs.iter().copied().find(|t| t.id() == id.as_ref());
                                        this.update(cx, |this, cx| {
                                            this.tab = picked;
                                            cx.notify();
                                        })
                                        .ok();
                                    }
                                }),
                        ),
                    )
                    .child(
                        IconButton::new("details-wrap", IconName::Menu, "Wrap lines")
                            .size(ControlSize::Small)
                            .selected(wrap)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wrap = !this.wrap;
                                cx.notify();
                            })),
                    )
                    .child(copy_button(
                        "details-copy-pane",
                        copied == Some("pane"),
                        "Copy",
                        cx.listener(move |this, _, _, cx| this.copy("pane", pane_copy.clone(), cx)),
                    ));
                col.child(
                    v_flex()
                        .rounded(radius::MD)
                        .border_1()
                        .border_color(c.border.default)
                        .overflow_hidden()
                        .child(tab_bar)
                        .child(
                            div()
                                .bg(c.surface.well)
                                .p_3()
                                .text_role(TextRole::Code)
                                .text_color(c.syntax.plain)
                                .when(!wrap, |el| el.whitespace_nowrap().overflow_x_hidden())
                                .child(if pane.is_empty() {
                                    "No content.".to_string()
                                } else {
                                    pane
                                }),
                        ),
                )
                .into_any_element()
            }
        };
        let id = self.row.record_id.clone().unwrap_or_default();
        let copied_id = self.copied == Some("id");
        if matches!(self.load, Load::Ready(_)) {
            let (badge, _) = self.status_badge();
            shell = shell.footer(
                div()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .child(self.footer_meta()),
            );
            for chip in self.extra_chips(&badge, cx) {
                shell = shell.footer(chip);
            }
            shell = shell.footer(div().flex_1());
        }
        shell = shell.footer(
            ButtonLike::new("details-copy-id", format!("Copy tool call id {id}"))
                .size(ControlSize::Small)
                .muted()
                .on_click(cx.listener(move |this, _, _, cx| this.copy("id", id.clone(), cx)))
                .child(
                    div()
                        .font_mono()
                        .text_role(TextRole::Caption)
                        .child(self.row.record_id.clone().unwrap_or_default()),
                )
                .child(
                    Icon::new(if copied_id {
                        IconName::Check
                    } else {
                        IconName::Copy
                    })
                    .size(IconSize::XSmall)
                    .color(if copied_id {
                        TextColor::Status(Tone::Success)
                    } else {
                        TextColor::Muted
                    }),
                ),
        );
        shell.child(body)
    }
}

fn first_line(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    if line.chars().count() > 160 {
        format!("{}…", line.chars().take(160).collect::<String>())
    } else {
        line.to_string()
    }
}

fn copy_button(
    id: &'static str,
    copied: bool,
    label: &str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    IconButton::new(
        id,
        if copied {
            IconName::Check
        } else {
            IconName::Copy
        },
        if copied {
            "Copied".to_string()
        } else {
            label.to_string()
        },
    )
    .size(ControlSize::Small)
    .on_click(on_click)
}

#[cfg(test)]
#[path = "tests/details.rs"]
mod tests;
