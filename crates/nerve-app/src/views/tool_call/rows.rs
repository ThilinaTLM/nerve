//! How the rows of a tool call's page look.

use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    StyledText, TextRun, div, prelude::FluentBuilder, relative, rems,
};
use nerve_ui::components::{CopyButton, code_runs, panel_card};
use nerve_ui::prelude::*;
use nerve_ui::selection::{Selectable, SourceMap, TextKind, TextSlot};
use nerve_ui::style::FONT_MONO;
use nerve_ui::style::radius;

use super::model::{Field, Format, Lines, Part, Row, SectionId, spans_on};
use super::{Hidden, Load, ToolCallPane};
use crate::transcript::rows::ToolStatus;
use crate::views::transcript::tools::chip_tone;
use crate::views::transcript::tools::image::ResultImage;
use crate::views::transcript::tools::output::terminal_runs;
use crate::views::transcript::tools::presentation::ToolView;
use crate::views::transcript::tools::presentation::activity::parse_ms;
use crate::views::transcript::tools::presentation::chips::{format_byte_size, format_duration};

impl ToolCallPane {
    pub(super) fn render_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(ix).cloned() else {
            return div().into_any_element();
        };
        let last_of_page = ix + 1 == self.rows.len();
        let content = match &row {
            Row::Heading => self.heading(cx),
            Row::Section(id) => self.section(*id, cx),
            Row::Line(part, line) => self.line(*part, *line, cx),
            Row::Field(field) => self.field(*field, cx),
            Row::Cut => self.cut(cx),
            Row::Image(asset) => div()
                .pt_1()
                .child(ResultImage::new(asset.clone()))
                .into_any_element(),
            Row::Note(text) => div()
                .px_2()
                .text_role(TextRole::Ui)
                .text_color(cx.theme().colors.text.muted)
                .child(*text)
                .into_any_element(),
            Row::Loading => loading(cx),
            Row::Failed => self.failed(cx),
        };
        let boxed = |ix: Option<usize>| ix.and_then(|ix| self.rows.get(ix)).is_some_and(Row::boxed);
        let page = div().w_full().px_4().when(last_of_page, |el| el.pb_4());
        if !row.boxed() {
            return page.child(content).into_any_element();
        }
        // Neighbouring rows are one box.
        let first = !boxed(ix.checked_sub(1));
        let last = !boxed(Some(ix + 1));
        page.child(
            div()
                .w_full()
                .bg(cx.theme().colors.surface.field)
                .when(first, |el| {
                    el.pt_1p5().rounded_tl(radius::MD).rounded_tr(radius::MD)
                })
                .when(last, |el| {
                    el.pb_1p5().rounded_bl(radius::MD).rounded_br(radius::MD)
                })
                .child(content),
        )
        .into_any_element()
    }

    /// What ran and how it went.
    fn heading(&self, cx: &App) -> AnyElement {
        let (status, tone) = self.status();
        let pres = &self.source.pres;
        let hub = self.hub.read(cx);
        // The daemon's home: it may run as another user or on another machine.
        let home = (hub.connection.read(cx).status())
            .map(|status| status.storage.user_home.as_str())
            .or(hub.index.read(cx).home());
        // A command says where it ran; other calls what they worked on.
        let target = match (&pres.view, &pres.primary) {
            (ToolView::Bash(_) | ToolView::Python(_) | ToolView::QuickScript(_), _) | (_, None) => {
                let cwd = super::input::working_directory(&self.source.row);
                crate::projects::tilde_path(cwd.unwrap_or(&self.source.cwd), home)
            }
            (_, Some(primary)) => primary.text.lines().next().unwrap_or_default().to_string(),
        };
        let open_path = pres.primary.as_ref().and_then(|p| p.open_path.clone());
        div()
            .pt_3()
            .child(
                panel_card(cx)
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Label::new(pres.name.clone())
                                    .role(TextRole::Heading)
                                    .weight(FontWeight::MEDIUM),
                            )
                            .child(Badge::new(status).tone(tone))
                            .child(div().flex_1())
                            .children(open_path.map(|path| {
                                Button::new("tool-open-editor", "Open in editor")
                                    .size(ControlSize::Small)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(move |_, _, cx| {
                                        crate::files::open::open_path(&path, None, cx)
                                    })
                            })),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_x_2()
                            .text_role(TextRole::Caption)
                            .text_color(cx.theme().colors.text.muted)
                            .when(!target.is_empty(), |el| {
                                el.child(div().min_w_0().truncate().child(target))
                            })
                            .child(self.timing()),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(FONT_MONO)
                                    .text_role(TextRole::Caption)
                                    .text_color(cx.theme().colors.text.muted)
                                    .child(SharedString::from(self.source.id.clone())),
                            )
                            .child(
                                CopyButton::new("copy-call-id", self.source.id.clone())
                                    .label("Copy tool call id"),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// `exit N` of a process, else the state in the call's tone.
    fn status(&self) -> (String, Tone) {
        let exit = match &self.source.pres.view {
            ToolView::Bash(view) => view.exit_code,
            ToolView::Python(view) => view.exit_code,
            _ => None,
        };
        if let Some(code) = exit {
            let tone = if code == 0 {
                Tone::Success
            } else {
                Tone::Destructive
            };
            return (format!("exit {code}"), tone);
        }
        let label = match self.source.row.status {
            ToolStatus::Drafting => "preparing",
            ToolStatus::Pending => "queued",
            ToolStatus::AwaitingApproval => "needs approval",
            ToolStatus::AwaitingInput => "needs input",
            ToolStatus::Running => "running",
            ToolStatus::Completed => "completed",
            ToolStatus::Failed => "failed",
            ToolStatus::Denied => "denied",
            ToolStatus::Cancelled => "cancelled",
        };
        (label.into(), chip_tone(self.source.pres.status.tone))
    }

    /// `3.3s · 1d ago`.
    fn timing(&self) -> String {
        let row = &self.source.row;
        let (started, finished) = (row.started_at.as_deref(), row.finished_at.as_deref());
        let duration = match (parse_ms(started), parse_ms(finished)) {
            (Some(from), Some(to)) if to >= from => Some(format_duration((to - from) as f64)),
            _ => None,
        };
        let age = finished
            .or(started)
            .map(crate::conversation_list::relative_time)
            .filter(|age| !age.is_empty())
            .map(|age| match age.as_str() {
                "now" => "just now".to_string(),
                _ => format!("{age} ago"),
            });
        let parts: Vec<String> = [duration, age].into_iter().flatten().collect();
        parts.join(" · ")
    }

    fn section(&self, id: SectionId, cx: &mut Context<Self>) -> AnyElement {
        let open = self.is_open(id);
        let (slug, title) = match id {
            SectionId::Input => ("input", self.input.title),
            // The change is above; this is what the agent read about it.
            SectionId::Output if self.input.title == "Change" => ("output", "Reply to the agent"),
            SectionId::Output => ("output", "Output"),
            SectionId::Raw => ("raw", "Raw JSON"),
        };
        let summary = match id {
            SectionId::Input if open => String::new(),
            SectionId::Input => self.input.summary(),
            SectionId::Output => match (&self.load, &self.output) {
                (Load::Loading, _) => "Loading…".into(),
                (Load::Failed(_), _) => "Could not load".into(),
                (_, Some(output)) => output.summary(),
                (_, None) => String::new(),
            },
            SectionId::Raw => (self.raw.as_ref())
                .map(|raw| format_byte_size(raw.text.len() as f64))
                .unwrap_or_default(),
        };
        let copy = self.section_text(id);
        let toggle = ButtonLike::new(SharedString::from(format!("section-{slug}")), title)
            .full_width()
            .expanded(open)
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(IconSize::Small)
                .color(TextColor::Muted),
            )
            .child(Label::new(title).weight(FontWeight::MEDIUM))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Caption)
                    .text_color(cx.theme().colors.text.muted)
                    .child(summary),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_section(id, cx)));
        h_flex()
            .pt_3()
            .pb_1()
            .gap_1()
            .child(div().flex_1().min_w_0().child(toggle))
            .when(
                id == SectionId::Output && open && self.output.is_some(),
                |el| {
                    el.child(
                        IconButton::new("wrap", IconName::Menu, "Wrap lines")
                            .tooltip(None)
                            .selected(self.wrap)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.wrap = !this.wrap;
                                this.side_scroll.reset();
                                this.list.remeasure();
                                cx.notify();
                            })),
                    )
                },
            )
            .when(
                id == SectionId::Output && open && self.indentable.is_some(),
                |el| {
                    el.child(
                        IconButton::new("indent-json", IconName::Code2, "Indent JSON")
                            .tooltip(None)
                            .selected(self.indent_json)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_indent_json(cx))),
                    )
                },
            )
            .when(!copy.is_empty(), |el| {
                el.child(
                    CopyButton::new(SharedString::from(format!("copy-{slug}")), copy)
                        .label(format!("Copy {}", title.to_lowercase())),
                )
            })
            .into_any_element()
    }

    /// The width of the line numbers' column, when the section has any.
    fn gutter(&self, part: Part) -> Option<gpui::Rems> {
        let parts: &[Part] = match part {
            Part::Before | Part::Hidden | Part::After => &[Part::Before, Part::Hidden, Part::After],
            Part::Input => &[Part::Input],
            Part::Raw => return None,
        };
        let largest = parts
            .iter()
            .filter_map(|part| self.lines(*part)?.numbers.iter().rev().flatten().next())
            .max()?;
        let digits = largest.to_string().len().max(2);
        Some(rems(0.5 * digits as f32))
    }

    fn line(&self, part: Part, ix: usize, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        let Some(lines) = self.lines(part) else {
            return div().into_any_element();
        };
        let text = lines.line(ix);
        let diff = (lines.format == Format::Diff).then(|| DiffLine::of(text));
        let background = match (diff, part) {
            (Some(DiffLine::Added), _) => Some(cx.theme().status(Tone::Success).background),
            (Some(DiffLine::Removed), _) => Some(cx.theme().status(Tone::Destructive).background),
            (_, Part::Hidden) => Some(c.surface.well),
            _ => None,
        };
        let runs = match diff {
            Some(diff) => diff.runs(text, cx),
            None => self.runs(part, lines, ix, cx),
        };
        let wrap = self.wrap || matches!(part, Part::Input | Part::Raw);
        let text = selectable(text, runs, cx);
        code_row(self.gutter(part), lines.numbers[ix], cx)
            .when_some(background, |el, background| el.bg(background))
            .child(if wrap {
                div().flex_1().min_w_0().child(text)
            } else {
                self.side_scroll.clip(text)
            })
            .into_any_element()
    }

    fn runs(&self, part: Part, lines: &Lines, ix: usize, cx: &App) -> Vec<TextRun> {
        let range = &lines.ranges[ix];
        if lines.format == Format::Terminal {
            let spans = spans_on(&lines.styles, range);
            return terminal_runs(range.len(), &spans, &cx.theme().colors);
        }
        let spans = self.spans.borrow();
        let spans = (spans.iter().find(|(of, _)| *of == part))
            .map(|(_, spans)| spans_on(spans, range))
            .unwrap_or_default();
        code_runs(lines.line(ix), &spans, cx)
    }

    /// An argument: its name, then its value as text.
    fn field(&self, ix: usize, cx: &App) -> AnyElement {
        let Some(Field { depth, name, value }) = self.input.fields.get(ix) else {
            return div().into_any_element();
        };
        h_flex()
            .items_start()
            .px_2()
            .gap_3()
            // Apart from the text above.
            .when(ix == 0 && self.input.lines.is_some(), |el| el.pt_1p5())
            .child(
                div()
                    .flex_none()
                    .w(rems(7.))
                    .pl(rems(0.75 * *depth as f32))
                    .truncate()
                    .text_role(TextRole::Code)
                    .text_color(cx.theme().colors.text.muted)
                    .child(name.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Code)
                    .child(selectable(value, code_runs(value, &[], cx), cx)),
            )
            .into_any_element()
    }

    /// Where the agent's copy was cut.
    fn cut(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(cut) = self.output.as_ref().and_then(|output| output.cut.as_ref()) else {
            return div().into_any_element();
        };
        let warning = cx.theme().status(Tone::Warning).background;
        let text = match &self.hidden {
            Hidden::Failed(error) => format!("Could not load the cut lines: {error}"),
            _ => format!(
                "Lines {}–{} were cut from what the agent saw · {}",
                cut.head + 1,
                cut.tail_start - 1,
                cut.omitted
            ),
        };
        let action = match &self.hidden {
            Hidden::Closed => "Show",
            Hidden::Loading => "Loading…",
            Hidden::Failed(_) => "Retry",
            Hidden::Open { .. } => "Hide",
        };
        let notice = h_flex()
            .px_2()
            .py_1()
            .gap_2()
            .bg(warning)
            .text_role(TextRole::Caption)
            .child(
                Icon::new(IconName::ChevronsUpDown)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            )
            .child(div().flex_1().min_w_0().child(text))
            .when(cut.path.is_some(), |el| {
                el.child(
                    Button::new("cut-lines", action)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .disabled(matches!(self.hidden, Hidden::Loading))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_hidden(cx))),
                )
            });
        div().py_1().child(notice).into_any_element()
    }

    fn failed(&self, cx: &mut Context<Self>) -> AnyElement {
        let Load::Failed(error) = &self.load else {
            return div().into_any_element();
        };
        h_flex()
            .px_2()
            .gap_2()
            .text_role(TextRole::Ui)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(cx.theme().colors.destructive.fg)
                    .child(format!("Could not load the output: {error}")),
            )
            .child(
                Button::new("retry", "Retry")
                    .style(ButtonStyle::Outlined)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fetch(cx);
                        this.update_rows();
                        cx.notify();
                    })),
            )
            .into_any_element()
    }
}

fn loading(cx: &App) -> AnyElement {
    v_flex()
        .gap_2()
        .px_2()
        .py_1()
        .children([0.7, 0.9, 0.55].map(|width| {
            div()
                .h(rems(0.625))
                .w(relative(width))
                .rounded(radius::SM)
                .bg(cx.theme().colors.element.background)
        }))
        .into_any_element()
}

fn code_row(gutter: Option<gpui::Rems>, number: Option<usize>, cx: &App) -> Div {
    h_flex()
        .items_start()
        .gap_3()
        .px_2()
        .text_role(TextRole::Code)
        .when_some(gutter, |el, width| {
            el.child(
                div()
                    .flex_none()
                    .w(width)
                    .text_right()
                    .text_color(cx.theme().colors.text.disabled)
                    .child(number.map(|number| number.to_string()).unwrap_or_default()),
            )
        })
}

/// A text of the page's selection.
fn selectable(text: &str, runs: Vec<TextRun>, cx: &App) -> AnyElement {
    if text.is_empty() {
        // Keeps the height of a line.
        return StyledText::new(" ").into_any_element();
    }
    let shared = SharedString::from(text.to_string());
    let styled = StyledText::new(shared.clone()).with_runs(runs);
    match TextSlot::current(cx, 0) {
        Some(slot) => {
            let layout = styled.layout().clone();
            let map = SourceMap::identity(text.len(), 0);
            Selectable::new(
                styled.into_any_element(),
                layout,
                slot,
                TextKind::Code,
                shared,
                map,
            )
            .into_any_element()
        }
        None => styled.into_any_element(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffLine {
    Added,
    Removed,
    /// File names and hunk positions.
    Header,
    Context,
}

impl DiffLine {
    fn of(line: &str) -> Self {
        if ["@@", "--- ", "+++ ", "diff ", "index "]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        {
            return Self::Header;
        }
        match line.as_bytes().first() {
            Some(b'+') => Self::Added,
            Some(b'-') => Self::Removed,
            _ => Self::Context,
        }
    }

    fn runs(self, line: &str, cx: &App) -> Vec<TextRun> {
        let c = &cx.theme().colors;
        let mut runs = code_runs(line, &[], cx);
        let Some(run) = runs.first().cloned() else {
            return runs;
        };
        let mark = match self {
            Self::Context => return runs,
            Self::Header => {
                runs[0].color = c.text.muted;
                return runs;
            }
            Self::Added => c.syntax.added,
            Self::Removed => c.syntax.removed,
        };
        let mut rest = run.clone();
        rest.len = run.len - 1;
        let mark = TextRun {
            len: 1,
            color: mark,
            ..run
        };
        if rest.len == 0 {
            vec![mark]
        } else {
            vec![mark, rest]
        }
    }
}
