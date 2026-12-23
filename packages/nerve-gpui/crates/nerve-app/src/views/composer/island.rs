//! The composer's header row, as the web's: prompt suggestion chips on the
//! left (wrapping onto more rows when they do not fit) and the activity
//! island (Back to lead, Agents, Commands, Jump to latest) at the top right;
//! on a narrow row the island drops its labels. Rendered from plain data
//! (`HeaderModel`) and callbacks (`HeaderActions`), so the composer and the
//! dev preview (`NERVE_GPUI_ISLAND_PREVIEW`) share it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, canvas, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ConversationSummaryStatus;
use nerve_client::contracts::{AsyncBash, AsyncBashStatus, ConversationSummary};
use nerve_ui::motion::{CUBIC_OUT, EDGE_SLIDE, Tween};
use nerve_ui::prelude::*;

use crate::views::transcript::LatestLink;

/// The chips' and the island's control height: the web's `h-control`, as
/// the composer toolbar.
const ROW: ControlSize = ControlSize::Large;
/// The island's labels give way to icon and count below this row width, in
/// rem (the web's `@max-sm`).
const COMPACT_BELOW: f32 = 24.;
/// How far the island is lifted above the chips' row, in rem.
const ISLAND_LIFT: f32 = 0.375;
/// Rows a list shows before older settled ones fold (the web's 6).
const VISIBLE_ROWS: usize = 6;

// --- data -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Agents,
    Commands,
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

/// The header row's width at the last layout; a change re-renders the owner.
#[derive(Default)]
pub(crate) struct HeaderLayout {
    row: Cell<Option<Pixels>>,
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
    pub open_command: WithId,
    pub stop_command: WithId,
    /// Send (or queue) a suggestion's prompt.
    pub send: WithId,
    /// Put a suggestion's prompt in the editor.
    pub draft: WithId,
    pub latest_exited: Callback,
    /// A measured width changed: re-render.
    pub relayout: Callback,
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

    /// The triggers drop their labels on a row narrower than 24rem (the
    /// web's `@max-sm/conversation-activity`).
    fn compact(&self, rem: Pixels) -> bool {
        self.layout
            .row
            .get()
            .is_some_and(|w| w < rems(COMPACT_BELOW).to_pixels(rem))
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

/// Records its parent's width; a change calls `relayout` after the frame.
fn probe(layout: Rc<HeaderLayout>, relayout: Callback) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            if layout.row.get() != Some(bounds.size.width) {
                layout.row.set(Some(bounds.size.width));
                let relayout = relayout.clone();
                window.defer(cx, move |window, cx| relayout(window, cx));
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

// --- rendering --------------------------------------------------------------

/// The header row above the composer card, as the web's composer header:
/// the suggestion chips wrap on the left and the activity island sits at
/// the top right, lifted 6 px (`-translate-y-1.5`) so it lines up with the
/// first row of chips. The row is empty (zero height) when neither shows;
/// the composer keeps its gap to the card either way, as the web's grid
/// does.
pub(crate) fn render_header(
    model: &HeaderModel,
    actions: &HeaderActions,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let suggestions = (model.suggestions_enabled && !model.suggestions.is_empty())
        .then(|| suggestion_chips(model, actions, cx));
    let compact = model.compact(window.rem_size());
    let island = render_island(model, actions, compact, cx);
    h_flex()
        .id("composer-header")
        .relative()
        .w_full()
        .min_w_0()
        .items_start()
        .justify_between()
        .gap_2()
        .child(probe(model.layout.clone(), actions.relayout.clone()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .children(suggestions),
        )
        .children(island.map(|island| {
            div()
                .flex_none()
                .relative()
                .top(rems(-ISLAND_LIFT))
                .child(island)
        }))
        .into_any_element()
}

/// The chips, wrapping onto more rows when they do not fit (the web's
/// `flex flex-wrap gap-1`).
fn suggestion_chips(model: &HeaderModel, actions: &HeaderActions, cx: &App) -> AnyElement {
    h_flex()
        .id("composer-suggestions")
        .role(Role::Group)
        .aria_label("Suggested prompt actions")
        .flex_wrap()
        .gap_1()
        .children(
            model
                .suggestions
                .iter()
                .enumerate()
                .map(|(ix, s)| suggestion_chip(ix, s, model, actions, cx)),
        )
        .into_any_element()
}

/// A suggestion: a click (Enter, Space) sends or queues it, a right-click
/// (Shift+F10, the Menu key) drafts it into the editor; the tooltip has
/// the description and the hint.
fn suggestion_chip(
    ix: usize,
    s: &SuggestionEntry,
    model: &HeaderModel,
    actions: &HeaderActions,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let send = actions.send.clone();
    let draft = actions.draft.clone();
    let key_draft = actions.draft.clone();
    let prompt = s.prompt.clone();
    let draft_prompt = s.prompt.clone();
    let key_prompt = s.prompt.clone();
    let tooltip = format!("{}\n{}\n{}", s.label, s.detail, model.hint());
    div()
        .id(("suggestion-wrap", ix))
        .flex_none()
        .max_w_full()
        .tooltip(Tooltip::text(tooltip))
        .on_mouse_down(MouseButton::Right, move |_, window, cx| {
            draft(draft_prompt.clone(), window, cx)
        })
        .on_key_down(move |event, window, cx| {
            if crate::views::transcript::is_menu_key(&event.keystroke) {
                key_draft(key_prompt.clone(), window, cx);
                cx.stop_propagation();
            }
        })
        .child(
            ButtonLike::new(
                ("suggestion", ix),
                SharedString::from(format!("{}. {}", s.label, model.hint())),
            )
            .style(ButtonStyle::Soft)
            .size(ROW)
            .muted()
            .on_click(move |_, window, cx| send(prompt.clone(), window, cx))
            .child(
                Icon::new(s.icon)
                    .size(IconSize::Medium)
                    .color(c.text.accent),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(s.label.clone()),
            ),
        )
        .into_any_element()
}

/// A titled list: header (title, live count) and scrolling rows.
fn list_panel(
    title: &'static str,
    running: Option<usize>,
    width: gpui::Rems,
    rows: Vec<AnyElement>,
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
        let open = actions.open_command.clone();
        let dismiss = actions.dismiss.clone();
        let id = command.id.clone();
        let open_id = command.id.clone();
        let label = command.label();
        h_flex()
            .id(("activity-command", ix))
            .role(Role::ListItem)
            .aria_label(SharedString::from(format!(
                "Open command tab: {} ({label})",
                command.first_line()
            )))
            .tooltip(Tooltip::text(command.command.clone()))
            .w_full()
            .h(ROW.height())
            .px_2()
            .gap_2()
            .rounded(nerve_ui::style::radius::MD)
            .cursor_pointer()
            .hover(|st| st.bg(c.ghost.hover))
            .on_click(move |_, window, cx| {
                dismiss(window, cx);
                open(open_id.clone(), window, cx);
            })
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
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        stop(id.clone(), window, cx);
                    }),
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
            cx,
        ),
        Section::Commands => list_panel(
            "Commands",
            Some(model.commands_running()),
            rems(26.),
            command_rows(model, actions, cx),
            cx,
        ),
    }
}

/// What an activity trigger shows: a spinner while some run, the section
/// icon with an attention dot, the label (not when compact) and the count.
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

/// As the web's trigger: a spinner while some run, the section icon, the
/// label (not when compact) and the count, all in the text colour.
fn trigger_children(content: &TriggerContent, compact: bool, cx: &App) -> Vec<AnyElement> {
    let c = cx.theme().colors.clone();
    let mut out = Vec::new();
    if content.running > 0 {
        out.push(
            Spinner::new()
                .size(IconSize::Medium)
                .color(TextColor::Default)
                .into_any_element(),
        );
    }
    out.push(
        div()
            .relative()
            .flex_none()
            .child(
                Icon::new(content.icon)
                    .size(IconSize::Medium)
                    .color(TextColor::Default),
            )
            .when_some(content.attention, |el, tone| {
                el.child(
                    div()
                        .absolute()
                        .top(rems(-0.125))
                        .right(rems(-0.1875))
                        .size(rems(0.4375))
                        .rounded_full()
                        .border_1()
                        .border_color(c.surface.elevated)
                        .bg(cx.theme().status(tone).fg),
                )
            })
            .into_any_element(),
    );
    if !compact {
        out.push(div().child(content.label).into_any_element());
    }
    out.push(
        div()
            .flex_none()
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

/// The island's frame, as the web's dock: a popover-coloured capsule with
/// a border and a small shadow, one control high plus its border.
pub(crate) fn capsule_frame(cx: &App) -> gpui::Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    h_flex()
        .id("activity-island")
        .role(Role::Group)
        .aria_label("Conversation activity and navigation")
        .flex_none()
        .rounded_md()
        .border_1()
        .border_color(c.border.default)
        .bg(c.surface.elevated)
        .shadow_sm()
        .overflow_hidden()
}

/// A square segment with one icon in the text colour (Back to lead, Jump to
/// latest): the web's ghost `size="icon"` button.
fn icon_segment(
    id: &'static str,
    icon: IconName,
    name: &'static str,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("{id}-tip")))
        .flex_none()
        .tooltip(Tooltip::text(name))
        .child(
            ButtonLike::new(id, name)
                .size(ROW)
                .square()
                .on_click(move |_, window, cx| on_click(window, cx))
                .child(
                    Icon::new(icon)
                        .size(IconSize::Large)
                        .color(TextColor::Default),
                ),
        )
}

/// The capsule: Back to lead, Agents, Commands and Jump to latest. Back
/// and Jump to latest slide in and out from their edge; Agents and
/// Commands open their lists. As on the web, only Back carries a visible
/// divider (the triggers' own transparent border hides the others).
fn render_island(
    model: &HeaderModel,
    actions: &HeaderActions,
    compact: bool,
    cx: &App,
) -> Option<AnyElement> {
    model.has_island().then(|| {
        let c = cx.theme().colors.clone();
        let mut row = capsule_frame(cx);
        if let Some(lead) = model.lead.clone() {
            let open = actions.open_agent.clone();
            row = row.child(EdgeSlide {
                id: "activity-back-edge".into(),
                present: true,
                width: rems(ROW.height().0) + rems(1. / 16.),
                on_exited: None,
                child: h_flex()
                    .flex_none()
                    .border_r_1()
                    .border_color(c.border.default)
                    .child(icon_segment(
                        "activity-back",
                        IconName::ArrowLeft,
                        "Back to lead",
                        move |window, cx| open(lead.clone(), window, cx),
                    ))
                    .into_any_element(),
            });
        }
        for (section, content) in activity_triggers(model) {
            let open = model.open == Some(section);
            let toggle = actions.toggle.clone();
            let dismiss = actions.dismiss.clone();
            let trigger = ButtonLike::new(
                match section {
                    Section::Agents => "activity-agents",
                    Section::Commands => "activity-commands",
                },
                trigger_name(&content),
            )
            .size(ROW)
            .expanded(open)
            .selected(open)
            .children(trigger_children(&content, compact, cx))
            .on_click(move |_, window, cx| toggle(section, window, cx));
            row = row.child(
                Popover::new(
                    match section {
                        Section::Agents => "activity-agents-popover",
                        Section::Commands => "activity-commands-popover",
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
                actions.latest_exited.clone(),
            ));
        }
        row.into_any_element()
    })
}

/// The capsule's "Jump to latest" segment, sliding in from the end.
pub(crate) fn latest_capsule_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    on_exited: Callback,
) -> AnyElement {
    let latest = latest.downgrade();
    EdgeSlide {
        id: "jump-to-latest-edge".into(),
        present: shown,
        width: rems(ROW.height().0),
        on_exited: Some(on_exited),
        child: icon_segment(
            "jump-to-latest",
            IconName::ArrowDown,
            "Jump to latest",
            move |_, cx| {
                if let Some(latest) = latest.upgrade() {
                    latest.update(cx, |latest, cx| latest.jump(cx));
                }
            },
        )
        .into_any_element(),
    }
    .into_any_element()
}

// --- motion ------------------------------------------------------------------

/// An island segment that slides in from its edge and back out (the web's
/// `transition:edge`: Svelte's `slide` on the x axis, 144 ms `cubicOut`
/// both ways): its width grows from zero, clipping the content, which is
/// opaque after the first twentieth (`slide`'s opacity). Reduced motion
/// shows and hides it at once.
#[derive(IntoElement)]
struct EdgeSlide {
    id: ElementId,
    present: bool,
    /// Full width, including a divider.
    width: gpui::Rems,
    on_exited: Option<Callback>,
    child: AnyElement,
}

impl RenderOnce for EdgeSlide {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| Tween::at(0.));
        let now = cx.background_executor().now();
        let reduce_motion = cx.reduce_motion();
        let target = if self.present { 1. } else { 0. };
        let frame = state.update(cx, |tween, _| {
            tween.frame(now, target, EDGE_SLIDE, CUBIC_OUT, reduce_motion)
        });
        if frame.animating {
            window.request_animation_frame();
        }
        if frame.settled
            && !self.present
            && let Some(handler) = self.on_exited
        {
            window.defer(cx, move |window, cx| handler(window, cx));
        }
        h_flex()
            .id(self.id)
            .flex_none()
            .w(rems(self.width.0 * frame.value))
            .overflow_hidden()
            .opacity((frame.value * 20.).min(1.))
            .child(self.child)
    }
}

#[cfg(test)]
#[path = "tests/island.rs"]
mod tests;
