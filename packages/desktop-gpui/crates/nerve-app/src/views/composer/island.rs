//! The composer's header row: prompt suggestion chips on the left and the
//! activity island (Back to lead, Agents, Commands, Jump to latest) on the
//! right, on one row of one height. Suggestions that do not fit go behind a
//! "+N" menu; on a narrow row the island drops its labels. Rendered from plain data (`HeaderModel`) and
//! callbacks (`HeaderActions`), so the composer and the dev preview
//! (`NERVE_GPUI_ISLAND_PREVIEW`) share it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    TextRun, Window, canvas, div, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::ConversationSummaryStatus;
use nerve_client::contracts::{AsyncBash, AsyncBashStatus, ConversationSummary};
use nerve_ui::motion::{MotionProfile, PresenceState};
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_SANS;

use crate::views::transcript::LatestLink;

/// One row height for suggestions and the island.
const ROW: ControlSize = ControlSize::Medium;
/// The island's labels give way to icon and count below this row width.
const COMPACT_BELOW: f32 = 560.;
/// Rows a list shows before older settled ones fold (the web's 6).
const VISIBLE_ROWS: usize = 6;
/// A suggestion label's longest run before it truncates.
const CHIP_LABEL_MAX: f32 = 12.;

// --- data -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Agents,
    Commands,
    Suggestions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AgentState {
    Working,
    NeedsYou,
    /// Idle on its own background work: still busy.
    Waiting,
    Failed,
    Stopped,
    Idle,
}

impl AgentState {
    pub(crate) fn of(summary: &ConversationSummary) -> Self {
        if summary.pending_input.is_some() {
            return AgentState::NeedsYou;
        }
        match summary.status {
            ConversationSummaryStatus::Running => AgentState::Working,
            ConversationSummaryStatus::Waiting => AgentState::Waiting,
            ConversationSummaryStatus::Failed => AgentState::Failed,
            ConversationSummaryStatus::Interrupted => AgentState::Stopped,
            ConversationSummaryStatus::Idle => AgentState::Idle,
        }
    }

    fn label(self) -> &'static str {
        match self {
            AgentState::Working => "Running",
            AgentState::NeedsYou => "Needs you",
            AgentState::Waiting => "Waiting for background work",
            AgentState::Failed => "Error",
            AgentState::Stopped => "Aborted",
            AgentState::Idle => "Idle",
        }
    }

    fn live(self) -> bool {
        matches!(self, AgentState::Working | AgentState::Waiting)
    }

    fn settled(self) -> bool {
        matches!(
            self,
            AgentState::Idle | AgentState::Stopped | AgentState::Failed
        )
    }

    fn glyph(self) -> AnyElement {
        let icon = |name: IconName, color: TextColor| {
            Icon::new(name)
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        };
        match self {
            AgentState::Working => Spinner::new()
                .size(IconSize::Small)
                .color(Tone::Info)
                .into_any_element(),
            AgentState::NeedsYou => icon(IconName::MessageCircleQuestion, Tone::Warning.into()),
            AgentState::Waiting => icon(IconName::Clock, Tone::Info.into()),
            AgentState::Failed => icon(IconName::CircleAlert, Tone::Destructive.into()),
            AgentState::Stopped => icon(IconName::CircleOff, TextColor::Muted),
            AgentState::Idle => icon(IconName::CircleCheck, TextColor::Muted),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct AgentEntry {
    pub id: String,
    pub name: SharedString,
    pub profile: Option<SharedString>,
    pub state: AgentState,
    /// The conversation on screen.
    pub viewed: bool,
}

impl AgentEntry {
    pub(crate) fn of(summary: &ConversationSummary, viewed: &str) -> Self {
        let name = summary.title.trim();
        Self {
            id: summary.id.clone(),
            name: if name.is_empty() {
                "Sub-agent".into()
            } else {
                name.to_string().into()
            },
            profile: summary.agent_profile.clone().map(Into::into),
            state: AgentState::of(summary),
            viewed: summary.id == viewed,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct CommandEntry {
    pub id: String,
    pub command: SharedString,
    pub status: AsyncBashStatus,
    pub exit_code: Option<i64>,
}

impl CommandEntry {
    fn running(&self) -> bool {
        self.status == AsyncBashStatus::Running
    }

    fn first_line(&self) -> SharedString {
        let line = self.command.trim().lines().next().unwrap_or("");
        if line.is_empty() {
            "(empty command)".into()
        } else {
            line.to_string().into()
        }
    }

    fn label(&self) -> String {
        match self.status {
            AsyncBashStatus::Running => "Running".into(),
            AsyncBashStatus::Completed => match self.exit_code {
                Some(0) | None => "Completed".into(),
                Some(code) => format!("Exit {code}"),
            },
            AsyncBashStatus::Failed => "Failed".into(),
            AsyncBashStatus::TimedOut => "Timed out".into(),
            AsyncBashStatus::Cancelled => "Cancelled".into(),
            #[allow(unreachable_patterns)]
            _ => "Lost".into(),
        }
    }

    fn failed(&self) -> bool {
        match self.status {
            AsyncBashStatus::Completed => self.exit_code.unwrap_or(0) != 0,
            AsyncBashStatus::Failed | AsyncBashStatus::TimedOut => true,
            _ => false,
        }
    }

    fn glyph(&self) -> AnyElement {
        let icon = |name: IconName, color: TextColor| {
            Icon::new(name)
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        };
        match self.status {
            AsyncBashStatus::Running => Spinner::new()
                .size(IconSize::Small)
                .color(Tone::Info)
                .into_any_element(),
            AsyncBashStatus::TimedOut => icon(IconName::ClockAlert, Tone::Warning.into()),
            AsyncBashStatus::Cancelled => icon(IconName::CircleOff, TextColor::Muted),
            _ if self.failed() => icon(IconName::CircleAlert, Tone::Destructive.into()),
            _ => icon(IconName::CircleCheck, Tone::Success.into()),
        }
    }
}

/// Every running command plus the five most recently settled (the web's
/// `islandCommands`).
pub(crate) fn command_entries(commands: &[AsyncBash]) -> Vec<CommandEntry> {
    let mut running: Vec<_> = commands
        .iter()
        .filter(|c| c.status == AsyncBashStatus::Running)
        .collect();
    running.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(a.id.cmp(&b.id)));
    let mut settled: Vec<_> = commands
        .iter()
        .filter(|c| c.status != AsyncBashStatus::Running)
        .collect();
    let finished = |c: &AsyncBash| {
        c.finished_at
            .clone()
            .unwrap_or_else(|| c.started_at.clone())
    };
    settled.sort_by(|a, b| finished(b).cmp(&finished(a)).then(a.id.cmp(&b.id)));
    settled.truncate(5);
    running
        .into_iter()
        .chain(settled)
        .map(|c| CommandEntry {
            id: c.id.clone(),
            command: c.command.clone().into(),
            status: c.status,
            exit_code: c.exit_code,
        })
        .collect()
}

#[derive(Clone, Debug)]
pub(crate) struct SuggestionEntry {
    pub label: SharedString,
    pub prompt: String,
    pub icon: IconName,
    /// Description, else the prompt (tooltip).
    pub detail: SharedString,
}

/// Rows to show and rows folded behind "Show N older": the visible prefix
/// extends through the last pinned item, and a single overflow row is
/// never folded alone.
fn fold<T>(items: &[T], pinned: impl Fn(&T) -> bool) -> (&[T], &[T]) {
    let last_pinned = items.iter().rposition(pinned).map_or(0, |i| i + 1);
    let budget = VISIBLE_ROWS.max(last_pinned);
    if items.len() <= budget + 1 {
        (items, &[])
    } else {
        items.split_at(budget)
    }
}

/// Widths measured at the last layout; a change re-renders the owner.
#[derive(Default)]
pub(crate) struct HeaderLayout {
    row: Cell<Option<Pixels>>,
    chips: Cell<Option<Pixels>>,
}

pub(crate) struct HeaderModel {
    pub suggestions: Vec<SuggestionEntry>,
    /// Suggestions are shown (the composer can take a prompt).
    pub suggestions_enabled: bool,
    /// The agent is running: suggestions queue instead of sending.
    pub busy: bool,
    pub agents: Vec<AgentEntry>,
    pub commands: Vec<CommandEntry>,
    /// The lead conversation, when a sub-agent is on screen.
    pub lead: Option<String>,
    pub open: Option<Section>,
    pub show_folded: bool,
    /// "Jump to latest": its link and whether it is offered. `None` once it
    /// has slid out.
    pub latest: Option<(Entity<LatestLink>, bool)>,
    pub layout: Rc<HeaderLayout>,
}

pub(crate) type Callback = Rc<dyn Fn(&mut Window, &mut App)>;
type WithId = Rc<dyn Fn(String, &mut Window, &mut App)>;
type WithSection = Rc<dyn Fn(Section, &mut Window, &mut App)>;

#[derive(Clone)]
pub(crate) struct HeaderActions {
    pub toggle: WithSection,
    pub dismiss: Callback,
    pub toggle_folded: Callback,
    pub open_agent: WithId,
    pub stop_command: WithId,
    /// Send (or queue) a suggestion's prompt.
    pub send: WithId,
    /// Put a suggestion's prompt in the editor.
    pub draft: WithId,
    pub latest_exited: Callback,
    /// A measured width changed: re-render.
    pub relayout: Callback,
}

pub(crate) struct Header {
    pub row: AnyElement,
    /// The row takes no height: only "Jump to latest" is up, floating above
    /// the card's end, so scrolling never moves the composer.
    pub floating: bool,
}

impl HeaderModel {
    fn agents_running(&self) -> usize {
        self.agents.iter().filter(|a| a.state.live()).count()
    }

    fn commands_running(&self) -> usize {
        self.commands.iter().filter(|c| c.running()).count()
    }

    fn has_island(&self) -> bool {
        !self.agents.is_empty()
            || !self.commands.is_empty()
            || self.lead.is_some()
            || self.latest.is_some()
    }

    fn compact(&self) -> bool {
        self.layout.row.get().is_some_and(|w| w < px(COMPACT_BELOW))
    }

    fn hint(&self) -> &'static str {
        if self.busy {
            "Click to queue: sends when the agent finishes · Right-click to add to the composer"
        } else {
            "Click to send · Right-click to add to the composer"
        }
    }
}

/// `"2/3"` while some run, else the total.
fn count(running: usize, total: usize) -> String {
    if running > 0 {
        format!("{running}/{total}")
    } else {
        total.to_string()
    }
}

// --- measuring --------------------------------------------------------------

/// Records its parent's width; a change calls `relayout` after the frame.
fn probe(
    cell: impl Fn(&HeaderLayout) -> &Cell<Option<Pixels>> + 'static,
    layout: Rc<HeaderLayout>,
    relayout: Callback,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let slot = cell(&layout);
            if slot.get() != Some(bounds.size.width) {
                slot.set(Some(bounds.size.width));
                let relayout = relayout.clone();
                window.defer(cx, move |window, cx| relayout(window, cx));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

fn text_width(text: &str, window: &Window) -> Pixels {
    let size = TextRole::Ui.size().to_pixels(window.rem_size());
    let run = TextRun {
        len: text.len(),
        font: gpui::font(FONT_SANS),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text.to_string().into(), size, &[run], None)
        .width
}

/// How many chips fit in `available`, leaving room for the overflow
/// button when some do not.
fn fit(widths: &[Pixels], available: Pixels, gap: Pixels, overflow: Pixels) -> usize {
    let total: Pixels = widths.iter().copied().fold(px(0.), |a, b| a + b)
        + gap * widths.len().saturating_sub(1) as f32;
    if total <= available {
        return widths.len();
    }
    let mut used = overflow;
    for (ix, w) in widths.iter().enumerate() {
        let next = used + *w + gap;
        if next > available {
            return ix;
        }
        used = next;
    }
    widths.len()
}

// --- rendering --------------------------------------------------------------

pub(crate) fn render_header(
    model: &HeaderModel,
    actions: &HeaderActions,
    window: &mut Window,
    cx: &mut App,
) -> Option<Header> {
    let suggestions = model.suggestions_enabled && !model.suggestions.is_empty();
    let activity = !model.agents.is_empty() || !model.commands.is_empty() || model.lead.is_some();
    if !suggestions && !activity {
        // "Jump to latest" alone comes and goes with scrolling: it floats.
        let island = render_island(model, actions, cx)?;
        return Some(Header {
            row: div()
                .relative()
                .w_full()
                .h_0()
                .child(div().absolute().right_0().bottom(rems(0.375)).child(island))
                .into_any_element(),
            floating: true,
        });
    }
    let suggestions = fitted_suggestions(model, actions, window, cx);
    let island = render_island(model, actions, cx);
    Some(Header {
        row: header_row(model, actions, suggestions, island).into_any_element(),
        floating: false,
    })
}

/// Suggestions take the space the island leaves.
fn header_row(
    model: &HeaderModel,
    actions: &HeaderActions,
    suggestions: Option<AnyElement>,
    island: Option<AnyElement>,
) -> gpui::Stateful<gpui::Div> {
    let layout = model.layout.clone();
    h_flex()
        .id("composer-header")
        .relative()
        .w_full()
        .h(ROW.height())
        .gap_2()
        .child(probe(|l| &l.row, layout.clone(), actions.relayout.clone()))
        .child(
            h_flex()
                .id("composer-suggestions")
                .role(Role::Group)
                .aria_label("Suggested prompt actions")
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .overflow_hidden()
                .child(probe(|l| &l.chips, layout, actions.relayout.clone()))
                .children(suggestions),
        )
        .children(island)
}

/// A suggestion: click sends or queues, right-click drafts; tooltip with
/// the description and the hint.
fn suggestion_chip(
    ix: usize,
    s: &SuggestionEntry,
    style: ButtonStyle,
    model: &HeaderModel,
    actions: &HeaderActions,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let send = actions.send.clone();
    let draft = actions.draft.clone();
    let prompt = s.prompt.clone();
    let draft_prompt = s.prompt.clone();
    let tooltip = format!("{}\n{}\n{}", s.label, s.detail, model.hint());
    div()
        .id(("suggestion-wrap", ix))
        .flex_none()
        .tooltip(Tooltip::text(tooltip))
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            draft(draft_prompt.clone(), window, cx)
        })
        .child(
            ButtonLike::new(
                ("suggestion", ix),
                SharedString::from(format!("{}. {}", s.label, model.hint())),
            )
            .style(style)
            .size(ROW)
            .muted()
            .on_click(move |_, window, cx| send(prompt.clone(), window, cx))
            .child(Icon::new(s.icon).size(IconSize::Small).color(c.text.accent))
            .child(
                div()
                    .max_w(rems(CHIP_LABEL_MAX))
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(s.label.clone()),
            ),
        )
        .into_any_element()
}

/// Chip widths as laid out (see `suggestion_chip`).
fn chip_widths(model: &HeaderModel, window: &Window) -> Vec<Pixels> {
    let rem = window.rem_size();
    let chrome = rems(1. + IconSize::Small.rems().0 + 0.25).to_pixels(rem) + px(2.);
    let max = rems(CHIP_LABEL_MAX).to_pixels(rem);
    model
        .suggestions
        .iter()
        .map(|s| chrome + text_width(&s.label, window).min(max) + px(1.))
        .collect()
}

/// Fits as many chips as the strip holds; the rest open from "+N".
fn fitted_suggestions(
    model: &HeaderModel,
    actions: &HeaderActions,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let style = ButtonStyle::Outlined;
    if !model.suggestions_enabled || model.suggestions.is_empty() {
        return None;
    }
    let rem = window.rem_size();
    let gap = rems(0.25).to_pixels(rem);
    let widths = chip_widths(model, window);
    let total = model.suggestions.len();
    let shown = match model.layout.chips.get() {
        Some(available) => {
            let overflow =
                text_width(&format!("+{total}"), window) + rems(1.).to_pixels(rem) + px(2.);
            fit(&widths, available, gap, overflow)
        }
        None => total,
    };
    let rest = total - shown;
    let open = model.open == Some(Section::Suggestions);
    let overflow = (rest > 0).then(|| {
        let toggle = actions.toggle.clone();
        let (label, name) = if shown == 0 {
            // Below a labelled button's width, the bulb and the count.
            let label = format!("Suggestions {total}");
            let fits = model.layout.chips.get().is_none_or(|available| {
                available >= text_width(&label, window) + rems(2.25).to_pixels(rem)
            });
            (
                if fits { label } else { total.to_string() },
                format!("Suggested prompts: {total}"),
            )
        } else {
            (format!("+{rest}"), format!("{rest} more suggested prompts"))
        };
        let trigger = ButtonLike::new("suggestions-more", SharedString::from(name))
            .style(style)
            .size(ROW)
            .muted()
            .expanded(open)
            .selected(open)
            .when(shown == 0, |el| {
                el.child(
                    Icon::new(IconName::Lightbulb)
                        .size(IconSize::Small)
                        .color(cx.theme().colors.text.accent),
                )
            })
            .child(div().whitespace_nowrap().child(label))
            .on_click(move |_, window, cx| toggle(Section::Suggestions, window, cx));
        let dismiss = actions.dismiss.clone();
        Popover::new("suggestions-more-popover", trigger)
            .placement(PopoverPlacement::AboveStart)
            .list_navigation()
            .when(open, |p| {
                p.content(suggestion_list(
                    model,
                    actions,
                    if shown == 0 { 0 } else { shown },
                    cx,
                ))
            })
            .on_dismiss(move |w, cx| dismiss(w, cx))
            .into_any_element()
    });
    Some(
        h_flex()
            .gap_1()
            .children(
                model.suggestions[..shown]
                    .iter()
                    .enumerate()
                    .map(|(ix, s)| suggestion_chip(ix, s, style, model, actions, cx)),
            )
            .children(overflow)
            .into_any_element(),
    )
}

/// The suggestions that did not fit, as a menu.
fn suggestion_list(
    model: &HeaderModel,
    actions: &HeaderActions,
    from: usize,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    list_panel(
        "Suggested prompts",
        None,
        rems(20.),
        model.suggestions[from..]
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let ix = from + i;
                let send = actions.send.clone();
                let draft = actions.draft.clone();
                let dismiss = actions.dismiss.clone();
                let prompt = s.prompt.clone();
                let draft_prompt = s.prompt.clone();
                div()
                    .id(("suggestion-row-wrap", ix))
                    .w_full()
                    .tooltip(Tooltip::text(format!("{}\n{}", s.label, s.detail)))
                    .on_mouse_down(MouseButton::Right, move |_, window, cx| {
                        draft(draft_prompt.clone(), window, cx)
                    })
                    .child(
                        ButtonLike::new(
                            ("suggestion-row", ix),
                            SharedString::from(format!("{}. {}", s.label, model.hint())),
                        )
                        .role(Role::MenuItem)
                        .full_width()
                        .on_click(move |_, window, cx| {
                            dismiss(window, cx);
                            send(prompt.clone(), window, cx)
                        })
                        .child(Icon::new(s.icon).size(IconSize::Small).color(c.text.accent))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .text_ellipsis()
                                .whitespace_nowrap()
                                .child(s.label.clone()),
                        ),
                    )
                    .into_any_element()
            })
            .collect(),
        Some(model.hint()),
        cx,
    )
}

/// A titled list: header (title, live count), scrolling rows, optional
/// footer caption.
fn list_panel(
    title: &'static str,
    running: Option<usize>,
    width: gpui::Rems,
    rows: Vec<AnyElement>,
    footer: Option<&'static str>,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    v_flex()
        .id(SharedString::from(format!("{title}-list")))
        .role(Role::List)
        .aria_label(title)
        .w(width)
        .text_role(TextRole::Ui)
        .child(
            h_flex()
                .h(rems(1.75))
                .px_2p5()
                .gap_2()
                .border_b_1()
                .border_color(c.border.variant)
                .child(Label::new(title).weight(gpui::FontWeight::MEDIUM))
                .when_some(running.filter(|r| *r > 0), |el, running| {
                    el.child(
                        h_flex()
                            .gap_1()
                            .child(Spinner::new().size(IconSize::XSmall).color(Tone::Info))
                            .child(
                                Label::new(format!("{running} running"))
                                    .role(TextRole::Caption)
                                    .color(Tone::Info),
                            ),
                    )
                }),
        )
        .child(
            v_flex()
                .id(SharedString::from(format!("{title}-rows")))
                .max_h(rems(18.))
                .overflow_y_scroll()
                .p_1()
                .gap_px()
                .children(rows),
        )
        .when_some(footer, |el, footer| {
            el.child(
                div()
                    .px_2p5()
                    .py_1()
                    .border_t_1()
                    .border_color(c.border.variant)
                    .child(
                        Label::new(footer)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    ),
            )
        })
        .into_any_element()
}

fn folded_toggle(folded: usize, shown: bool, actions: &HeaderActions) -> AnyElement {
    let toggle = actions.toggle_folded.clone();
    ButtonLike::new(
        "activity-folded",
        SharedString::from(format!(
            "{} {folded} older",
            if shown { "Hide" } else { "Show" }
        )),
    )
    .expanded(shown)
    .full_width()
    .muted()
    .on_click(move |_, window, cx| toggle(window, cx))
    .child(
        div().w(rems(0.875)).flex_none().child(
            Icon::new(if shown {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .size(IconSize::Small)
            .color(TextColor::Muted),
        ),
    )
    .child(format!(
        "{} {folded} older",
        if shown { "Hide" } else { "Show" }
    ))
    .into_any_element()
}

fn agent_rows(model: &HeaderModel, actions: &HeaderActions) -> Vec<AnyElement> {
    let (rows, folded) = fold(&model.agents, |a| a.viewed || !a.state.settled());
    let row = |ix: usize, agent: &AgentEntry| {
        let open = actions.open_agent.clone();
        let dismiss = actions.dismiss.clone();
        let id = agent.id.clone();
        let name = match &agent.profile {
            Some(p) => format!("Open {} ({p}): {}", agent.name, agent.state.label()),
            None => format!("Open {}: {}", agent.name, agent.state.label()),
        };
        div()
            .id(("activity-agent-wrap", ix))
            .w_full()
            .tooltip(Tooltip::text(format!(
                "{}\n{}",
                agent.name,
                agent.state.label()
            )))
            .child(
                ButtonLike::new(("activity-agent", ix), SharedString::from(name))
                    .role(Role::ListItem)
                    .full_width()
                    .selected(agent.viewed)
                    .on_click(move |_, window, cx| {
                        dismiss(window, cx);
                        open(id.clone(), window, cx)
                    })
                    .child(
                        h_flex()
                            .flex_none()
                            .w(rems(0.875))
                            .justify_center()
                            .child(agent.state.glyph()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .child(agent.name.clone()),
                    )
                    .when_some(agent.profile.clone(), |el, p| {
                        el.child(div().max_w(rems(6.)).overflow_hidden().child(Badge::new(p)))
                    }),
            )
            .into_any_element()
    };
    let mut out: Vec<_> = rows.iter().enumerate().map(|(ix, a)| row(ix, a)).collect();
    if !folded.is_empty() {
        out.push(folded_toggle(folded.len(), model.show_folded, actions));
        if model.show_folded {
            out.extend(
                folded
                    .iter()
                    .enumerate()
                    .map(|(ix, a)| row(rows.len() + ix, a)),
            );
        }
    }
    out
}

fn command_rows(model: &HeaderModel, actions: &HeaderActions, cx: &App) -> Vec<AnyElement> {
    let c = cx.theme().colors.clone();
    let (rows, folded) = fold(&model.commands, CommandEntry::running);
    let row = |ix: usize, command: &CommandEntry| {
        let stop = actions.stop_command.clone();
        let id = command.id.clone();
        let label = command.label();
        h_flex()
            .id(("activity-command", ix))
            .role(Role::ListItem)
            .aria_label(SharedString::from(format!(
                "{} ({label})",
                command.first_line()
            )))
            .tooltip(Tooltip::text(command.command.clone()))
            .w_full()
            .h(ROW.height())
            .px_2()
            .gap_2()
            .rounded(nerve_ui::style::radius::MD)
            .hover(|st| st.bg(c.ghost.hover))
            .child(
                h_flex()
                    .flex_none()
                    .w(rems(0.875))
                    .justify_center()
                    .child(command.glyph()),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(command.first_line())
                        .role(TextRole::Code)
                        .truncate(),
                ),
            )
            .when(!command.running(), |el| {
                el.child(Label::new(label.clone()).role(TextRole::Caption).color(
                    if command.failed() {
                        TextColor::Status(Tone::Destructive)
                    } else {
                        TextColor::Muted
                    },
                ))
            })
            .when(command.running(), |el| {
                el.child(
                    IconButton::new(
                        ("activity-command-stop", ix),
                        IconName::Square,
                        "Stop command",
                    )
                    .size(ControlSize::Compact)
                    .on_click(move |_, window, cx| stop(id.clone(), window, cx)),
                )
            })
            .into_any_element()
    };
    let mut out: Vec<_> = rows.iter().enumerate().map(|(ix, c)| row(ix, c)).collect();
    if !folded.is_empty() {
        out.push(folded_toggle(folded.len(), model.show_folded, actions));
        if model.show_folded {
            out.extend(
                folded
                    .iter()
                    .enumerate()
                    .map(|(ix, c)| row(rows.len() + ix, c)),
            );
        }
    }
    out
}

fn section_list(
    section: Section,
    model: &HeaderModel,
    actions: &HeaderActions,
    cx: &App,
) -> AnyElement {
    match section {
        Section::Agents => list_panel(
            "Agents",
            Some(model.agents_running()),
            rems(22.),
            agent_rows(model, actions),
            None,
            cx,
        ),
        Section::Commands => list_panel(
            "Commands",
            Some(model.commands_running()),
            rems(26.),
            command_rows(model, actions, cx),
            None,
            cx,
        ),
        Section::Suggestions => suggestion_list(model, actions, 0, cx),
    }
}

/// What an activity trigger shows: running spinner or section icon, an
/// attention dot, the label (not when compact) and the count.
struct TriggerContent {
    icon: IconName,
    label: &'static str,
    running: usize,
    total: usize,
    attention: Option<Tone>,
}

fn activity_triggers(model: &HeaderModel) -> Vec<(Section, TriggerContent)> {
    let mut out = Vec::new();
    if !model.agents.is_empty() {
        let attention = if model.agents.iter().any(|a| a.state == AgentState::NeedsYou) {
            Some(Tone::Warning)
        } else if model.agents.iter().any(|a| a.state == AgentState::Failed) {
            Some(Tone::Destructive)
        } else {
            None
        };
        out.push((
            Section::Agents,
            TriggerContent {
                icon: IconName::Users,
                label: "Agents",
                running: model.agents_running(),
                total: model.agents.len(),
                attention,
            },
        ));
    }
    if !model.commands.is_empty() {
        out.push((
            Section::Commands,
            TriggerContent {
                icon: IconName::Terminal,
                label: "Commands",
                running: model.commands_running(),
                total: model.commands.len(),
                attention: model
                    .commands
                    .iter()
                    .any(CommandEntry::failed)
                    .then_some(Tone::Destructive),
            },
        ));
    }
    out
}

fn trigger_children(content: &TriggerContent, compact: bool, cx: &App) -> Vec<AnyElement> {
    let c = cx.theme().colors.clone();
    // Compact triggers keep the section icon: the label no longer tells
    // Agents from Commands, and the tinted count already says "running".
    let glyph = if content.running > 0 && !compact {
        Spinner::new()
            .size(IconSize::Small)
            .color(Tone::Info)
            .into_any_element()
    } else {
        Icon::new(content.icon)
            .size(IconSize::Small)
            .color(TextColor::Muted)
            .into_any_element()
    };
    let mut out = vec![
        div()
            .relative()
            .flex_none()
            .child(glyph)
            .when_some(content.attention, |el, tone| {
                el.child(
                    div()
                        .absolute()
                        .top(rems(-0.125))
                        .right(rems(-0.1875))
                        .size(rems(0.4375))
                        .rounded_full()
                        .border_1()
                        .border_color(c.surface.chrome)
                        .bg(cx.theme().status(tone).fg),
                )
            })
            .into_any_element(),
    ];
    if !compact {
        out.push(div().child(content.label).into_any_element());
    }
    out.push(
        div()
            .when(content.running > 0, |el| el.text_color(c.info.fg))
            .child(count(content.running, content.total))
            .into_any_element(),
    );
    out
}

fn trigger_name(content: &TriggerContent) -> SharedString {
    format!(
        "{}: {} running, {} retained",
        content.label, content.running, content.total
    )
    .into()
}

// --- the island -------------------------------------------------------------

fn capsule_divider(cx: &App) -> impl IntoElement {
    div()
        .flex_none()
        .h(rems(0.875))
        .w(px(1.))
        .bg(cx.theme().colors.border.default)
}

/// The island's frame: a flat segmented capsule as tall as a chip.
pub(crate) fn capsule_frame(cx: &App) -> gpui::Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    h_flex()
        .id("activity-island")
        .role(Role::Group)
        .aria_label("Conversation activity and navigation")
        .flex_none()
        .h(ROW.height())
        .rounded_md()
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.chrome)
        .overflow_hidden()
}

/// The capsule: Back to lead, Agents, Commands and Jump to latest as
/// segments split by hairlines; Agents and Commands open their lists.
fn render_island(model: &HeaderModel, actions: &HeaderActions, cx: &App) -> Option<AnyElement> {
    let compact = model.compact();
    model.has_island().then(|| {
        let segment = ControlSize::Small;
        let mut row = capsule_frame(cx);
        let mut first = true;
        if let Some(lead) = model.lead.clone() {
            let open = actions.open_agent.clone();
            row = row.child(
                IconButton::new("activity-back", IconName::ArrowLeft, "Back to lead")
                    .size(segment)
                    .on_click(move |_, window, cx| open(lead.clone(), window, cx)),
            );
            first = false;
        }
        for (section, content) in activity_triggers(model) {
            if !first {
                row = row.child(capsule_divider(cx));
            }
            first = false;
            let open = model.open == Some(section);
            let toggle = actions.toggle.clone();
            let dismiss = actions.dismiss.clone();
            let trigger = ButtonLike::new(
                match section {
                    Section::Agents => "activity-agents",
                    _ => "activity-commands",
                },
                trigger_name(&content),
            )
            .size(segment)
            .muted()
            .expanded(open)
            .selected(open)
            .children(trigger_children(&content, compact, cx))
            .on_click(move |_, window, cx| toggle(section, window, cx));
            row = row.child(
                Popover::new(
                    match section {
                        Section::Agents => "activity-agents-popover",
                        _ => "activity-commands-popover",
                    },
                    trigger,
                )
                .placement(PopoverPlacement::AboveEnd)
                .list_navigation()
                .when(open, |p| {
                    p.content(section_list(section, model, actions, cx))
                })
                .on_dismiss(move |w, cx| dismiss(w, cx)),
            );
        }
        if let Some((latest, shown)) = &model.latest {
            row = row.child(latest_capsule_segment(
                latest,
                *shown,
                !first,
                actions.latest_exited.clone(),
                cx,
            ));
        }
        row.into_any_element()
    })
}

/// The capsule's "Jump to latest" segment, sliding in from the end
/// with its divider.
pub(crate) fn latest_capsule_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    lead: bool,
    on_exited: Callback,
    cx: &App,
) -> AnyElement {
    let latest = latest.downgrade();
    let size = ControlSize::Small;
    EdgeSlide {
        id: "jump-to-latest-edge".into(),
        present: shown,
        width: rems(size.height().0 + if lead { 1. / 16. } else { 0. }),
        on_exited: Some(on_exited),
        child: h_flex()
            .flex_none()
            .when(lead, |el| el.child(capsule_divider(cx)))
            .child(
                IconButton::new("jump-to-latest", IconName::ArrowDown, "Jump to latest")
                    .size(size)
                    .on_click(move |_, _, cx| {
                        if let Some(latest) = latest.upgrade() {
                            latest.update(cx, |latest, cx| latest.jump(cx));
                        }
                    }),
            )
            .into_any_element(),
    }
    .into_any_element()
}

// --- motion ------------------------------------------------------------------

/// An island segment that slides in from its edge and back out (the web's
/// `transition:edge`, Svelte's `slide` on the x axis): its width grows from
/// zero over the entrance, clipping the content, with the opacity of a
/// `Presence`. Reduced motion shows and hides it at once.
#[derive(IntoElement)]
struct EdgeSlide {
    id: ElementId,
    present: bool,
    /// Full width, including the gap or divider in front.
    width: gpui::Rems,
    on_exited: Option<Callback>,
    child: AnyElement,
}

impl RenderOnce for EdgeSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| PresenceState::default());
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let frame = state.update(cx, |state, _| {
            state.frame(
                now,
                self.present,
                true,
                MotionProfile::Standard,
                Duration::ZERO,
                reduce_motion,
            )
        });
        if frame.animating {
            window.request_animation_frame();
        }
        if frame.just_exited
            && let Some(handler) = self.on_exited
        {
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        h_flex()
            .id(self.id)
            .flex_none()
            .h_full()
            .w(rems(self.width.0 * frame.opacity))
            .overflow_hidden()
            .opacity(frame.opacity)
            .child(self.child)
    }
}

#[cfg(test)]
#[path = "tests/island.rs"]
mod tests;
