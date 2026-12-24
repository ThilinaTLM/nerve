//! The composer's header row: small prompt suggestion chips on the left
//! (wrapping onto more rows when they do not fit) and the activity capsule at
//! the right (Back to lead, sub-agents, commands, Jump to latest). The capsule
//! is one flat bar of counts as high as the chips; opening it grows the same
//! surface into the list, with the counts as its tabs
//! ([`ExpandingBar`](nerve_ui::prelude::ExpandingBar)). Rendered from plain
//! data (`HeaderModel`) and callbacks (`HeaderActions`), so the composer and
//! the dev preview (`NERVE_GPUI_ISLAND_PREVIEW`) share it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas,
    div, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::ConversationSummaryStatus;
use nerve_client::contracts::{AsyncBash, AsyncBashStatus, ConversationSummary};
use nerve_ui::motion::{BAR_GROW, CUBIC_OUT, EDGE_SLIDE, EMPHASIZED_OUT, Tween};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use crate::background_work::{AgentModel, agent_since, command_summary, running_time, tip};
use crate::composer::state::ComposerState;
use crate::relative_time::{RelativeStyle, now_ms, relative_time_label};
use crate::transcript::parse_ms;
use crate::views::transcript::LatestLink;

/// The chips and the closed capsule.
const CHIP: ControlSize = ExpandingBar::CLOSED;
/// A list's rows.
const ROW: ControlSize = ControlSize::Large;
/// The open list's width and most height, in rem.
const LIST_WIDTH: f32 = 22.;
const LIST_HEIGHT: f32 = 17.;
/// Finished rows a list shows before older ones fold.
const SETTLED_ROWS: usize = 3;

// --- data -------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Agents,
    Commands,
}

/// How one sub-agent or command stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WorkState {
    Running,
    /// A sub-agent idle on its own background work: still busy.
    Waiting,
    Failed(SharedString),
    Stopped,
    Done,
}

impl WorkState {
    fn of_agent(summary: &ConversationSummary) -> Self {
        match summary.status {
            ConversationSummaryStatus::Running => Self::Running,
            ConversationSummaryStatus::Waiting => Self::Waiting,
            _ if summary.pending_work => Self::Waiting,
            ConversationSummaryStatus::Failed => Self::Failed("Error".into()),
            ConversationSummaryStatus::Interrupted => Self::Stopped,
            ConversationSummaryStatus::Idle => Self::Done,
        }
    }

    fn of_command(command: &AsyncBash) -> Self {
        match command.status {
            AsyncBashStatus::Running => Self::Running,
            AsyncBashStatus::Completed => match command.exit_code {
                Some(0) | None => Self::Done,
                Some(code) => Self::Failed(format!("Exit {code}").into()),
            },
            AsyncBashStatus::Failed => Self::Failed("Failed".into()),
            AsyncBashStatus::TimedOut => Self::Failed("Timed out".into()),
            AsyncBashStatus::Cancelled => Self::Stopped,
            AsyncBashStatus::Lost => Self::Failed("Lost".into()),
        }
    }

    pub(crate) fn live(&self) -> bool {
        matches!(self, Self::Running | Self::Waiting)
    }

    fn failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }

    fn label(&self) -> SharedString {
        match self {
            Self::Running => "Running".into(),
            Self::Waiting => "Waiting for background work".into(),
            Self::Failed(why) => why.clone(),
            Self::Stopped => "Stopped".into(),
            Self::Done => "Finished".into(),
        }
    }

    /// Live work pulses, a dot for a sub-agent and a prompt for a command.
    fn glyph(&self, section: Section) -> AnyElement {
        let icon = |name: IconName, color: TextColor| {
            Icon::new(name)
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        };
        match self {
            Self::Running | Self::Waiting => live_glyph(section, rems(0.5), IconSize::Small),
            Self::Failed(_) => icon(IconName::CircleAlert, Tone::Destructive.into()),
            Self::Stopped => icon(IconName::Minus, TextColor::Muted),
            Self::Done => icon(IconName::Check, TextColor::Muted),
        }
    }
}

fn live_glyph(section: Section, dot: gpui::Rems, icon: IconSize) -> AnyElement {
    match section {
        Section::Agents => StatusDot::new(Tone::Info)
            .size(dot)
            .pulse(true)
            .into_any_element(),
        Section::Commands => Icon::new(IconName::Terminal)
            .size(icon)
            .color(Tone::Info)
            .pulse(true)
            .into_any_element(),
    }
}

/// One sub-agent or background command in a list.
#[derive(Clone, Debug)]
pub(crate) struct WorkEntry {
    pub id: String,
    /// The sub-agent's name, or the part of the command that says what it does.
    pub name: SharedString,
    /// The name, or the whole command.
    pub title: SharedString,
    /// "Opus 5.6 med"; none for a command.
    pub model: Option<SharedString>,
    pub state: WorkState,
    pub since_ms: Option<i64>,
    /// RFC 3339, once it no longer runs.
    pub ended_at: Option<String>,
    /// The conversation on screen.
    pub viewed: bool,
}

impl WorkEntry {
    fn agent(summary: &ConversationSummary, viewed: &str, state: &ComposerState) -> Self {
        let name: SharedString = match summary.title.trim() {
            "" => "Sub-agent".into(),
            title => title.to_string().into(),
        };
        Self {
            id: summary.id.clone(),
            title: name.clone(),
            name,
            model: AgentModel::of(summary).map(|model| model.label(state).into()),
            state: WorkState::of_agent(summary),
            since_ms: parse_ms(agent_since(summary)),
            ended_at: Some(summary.updated_at.clone()),
            viewed: summary.id == viewed,
        }
    }

    fn command(command: &AsyncBash) -> Self {
        let name = match command_summary(&command.command) {
            name if name.is_empty() => "(empty command)".to_string(),
            name => name,
        };
        Self {
            id: command.id.clone(),
            name: name.into(),
            title: command.command.trim().to_string().into(),
            model: None,
            state: WorkState::of_command(command),
            since_ms: parse_ms(&command.started_at),
            ended_at: command.finished_at.clone(),
            viewed: false,
        }
    }

    /// The time so far, or how it ended and when.
    fn time(&self, style: RelativeStyle) -> Option<String> {
        if self.state.live() {
            return running_time(self.since_ms);
        }
        let ended = relative_time_label(self.ended_at.as_deref(), style, now_ms());
        (!ended.is_empty()).then_some(ended)
    }

    fn tip(&self) -> String {
        let model = self.model.as_ref().map(ToString::to_string);
        let time = match (&self.state, self.time(RelativeStyle::Long)) {
            (state, time) if state.live() => time,
            (state, Some(time)) => Some(format!("{} {time}", state.label())),
            (state, None) => Some(state.label().to_string()),
        };
        tip(&self.title, model, time)
    }
}

/// The lead's sub-agents: live ones first, then the most recently finished.
pub(crate) fn agent_entries(
    agents: &[ConversationSummary],
    viewed: &str,
    state: &ComposerState,
) -> Vec<WorkEntry> {
    let mut entries: Vec<_> = agents
        .iter()
        .map(|agent| WorkEntry::agent(agent, viewed, state))
        .collect();
    entries.sort_by(|a, b| {
        let live = b.state.live().cmp(&a.state.live());
        live.then_with(|| match a.state.live() {
            true => std::cmp::Ordering::Equal,
            false => b.ended_at.cmp(&a.ended_at),
        })
    });
    entries
}

/// Every running command plus the five most recently settled (the web's
/// `islandCommands`).
pub(crate) fn command_entries(commands: &[AsyncBash]) -> Vec<WorkEntry> {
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
        .map(WorkEntry::command)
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

/// Rows to show and rows folded behind "N older": every row up to the last
/// pinned one, and a few after it. A single row is never folded alone.
fn fold<T>(items: &[T], pinned: impl Fn(&T) -> bool) -> (&[T], &[T]) {
    let last_pinned = items.iter().rposition(pinned).map_or(0, |i| i + 1);
    let shown = last_pinned + SETTLED_ROWS;
    if items.len() <= shown + 1 {
        (items, &[])
    } else {
        items.split_at(shown)
    }
}

type Place = Rc<Cell<Option<Bounds<Pixels>>>>;

/// What the header row keeps between renders.
#[derive(Default)]
pub(crate) struct HeaderLayout {
    /// The row's width at the last layout; a change re-renders the owner.
    row: Cell<Option<Pixels>>,
    /// The list on show, kept while the capsule closes.
    section: Cell<Option<Section>>,
    /// The bar and its two tabs, for the highlight that slides between them.
    bar: Place,
    tabs: [Place; 2],
    slide: RefCell<Tween>,
}

pub(crate) struct HeaderModel {
    pub suggestions: Vec<SuggestionEntry>,
    /// Suggestions are shown (the composer can take a prompt).
    pub suggestions_enabled: bool,
    /// The agent is running: suggestions queue instead of sending.
    pub busy: bool,
    pub agents: Vec<WorkEntry>,
    pub commands: Vec<WorkEntry>,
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
    pub stop_agent: WithId,
    /// Send (or queue) a suggestion's prompt.
    pub send: WithId,
    /// Put a suggestion's prompt in the editor.
    pub draft: WithId,
    pub latest_exited: Callback,
    /// A measured width changed: re-render.
    pub relayout: Callback,
}

impl HeaderModel {
    fn entries(&self, section: Section) -> &[WorkEntry] {
        match section {
            Section::Agents => &self.agents,
            Section::Commands => &self.commands,
        }
    }

    fn has_island(&self) -> bool {
        !self.agents.is_empty()
            || !self.commands.is_empty()
            || self.lead.is_some()
            || self.latest.is_some()
    }

    fn hint(&self) -> &'static str {
        if self.busy {
            "Click to queue: sends when the agent finishes · Right-click to add to the composer"
        } else {
            "Click to send · Right-click to add to the composer"
        }
    }
}

// --- rendering --------------------------------------------------------------

/// The header row above the composer card. It is empty (zero height) when
/// neither part shows; the composer keeps its gap to the card either way.
pub(crate) fn render_header(
    model: &HeaderModel,
    actions: &HeaderActions,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let suggestions = (model.suggestions_enabled && !model.suggestions.is_empty())
        .then(|| suggestion_chips(model, actions, cx));
    let island = render_island(model, actions, window, cx);
    h_flex()
        .id("composer-header")
        .relative()
        .w_full()
        .min_w_0()
        // Beside the last line of wrapped chips, next to the card.
        .items_end()
        .justify_between()
        .gap_2()
        .child(width_probe({
            let (layout, relayout) = (model.layout.clone(), actions.relayout.clone());
            move |width, window, cx| {
                if layout.row.replace(Some(width)) != Some(width) {
                    relayout(window, cx);
                }
            }
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .children(suggestions),
        )
        .children(island)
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
        .on_menu_gesture(move |_, window, cx| draft(draft_prompt.clone(), window, cx))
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
            .size(CHIP)
            .muted()
            .on_click(move |_, window, cx| send(prompt.clone(), window, cx))
            .child(
                Icon::new(s.icon)
                    .size(IconSize::XSmall)
                    .color(c.text.accent),
            )
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_role(TextRole::Caption)
                    .child(s.label.clone()),
            ),
        )
        .into_any_element()
}

// --- the lists ---------------------------------------------------------------

fn older_toggle(folded: usize, shown: bool, actions: &HeaderActions) -> AnyElement {
    let toggle = actions.toggle_folded.clone();
    let label = if shown {
        "Show less".to_string()
    } else {
        format!("{folded} older")
    };
    ButtonLike::new("activity-folded", label.clone())
        .size(ROW)
        .expanded(shown)
        .full_width()
        .muted()
        .on_click(move |_, window, cx| toggle(window, cx))
        .child(label)
        .into_any_element()
}

/// Glyph, name, a sub-agent's model, and the time or how it ended. Stop takes
/// the time's place while the pointer is on a running row.
fn work_row(
    section: Section,
    ix: usize,
    entry: &WorkEntry,
    actions: &HeaderActions,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let (open, stop, kind) = match section {
        Section::Agents => (&actions.open_agent, &actions.stop_agent, "agent"),
        Section::Commands => (&actions.open_command, &actions.stop_command, "command"),
    };
    let (open, stop) = (open.clone(), stop.clone());
    let dismiss = actions.dismiss.clone();
    let (open_id, stop_id) = (entry.id.clone(), entry.id.clone());
    let group: SharedString = format!("activity-{kind}-{ix}").into();
    let live = entry.state.live();
    let bright = live || entry.viewed || entry.state.failed();
    let end = match &entry.state {
        WorkState::Failed(why) => Label::new(why.clone()).color(Tone::Destructive),
        WorkState::Stopped => Label::new("Stopped").color(TextColor::Muted),
        _ => Label::new(entry.time(RelativeStyle::Compact).unwrap_or_default())
            .color(TextColor::Muted),
    }
    .role(TextRole::Caption);
    let tooltip = {
        let entry = entry.clone();
        move |_: &App| entry.tip()
    };
    h_flex()
        .id(group.clone())
        .group(group.clone())
        .role(Role::ListItem)
        .aria_label(SharedString::from(format!(
            "Open {}: {}",
            entry.name,
            entry.state.label()
        )))
        .tooltip(Tooltip::live(tooltip))
        .flex_none()
        .w_full()
        .h(ROW.height())
        .px_2()
        .gap_2()
        .rounded(radius::MD)
        .border_1()
        .border_color(gpui::transparent_black())
        .when(entry.viewed, |el| el.bg(c.ghost.selected))
        .cursor_pointer()
        .tab_index(0)
        .hover(|st| st.bg(c.ghost.hover))
        .focus_visible(|st| st.border_color(c.border.focused))
        .on_click(move |_, window, cx| {
            dismiss(window, cx);
            open(open_id.clone(), window, cx);
        })
        .child(
            h_flex()
                .flex_none()
                .w(rems(0.875))
                .justify_center()
                .child(entry.state.glyph(section)),
        )
        .child(
            div().flex_1().min_w_0().child(
                Label::new(entry.name.clone())
                    .role(match section {
                        Section::Agents => TextRole::Ui,
                        Section::Commands => TextRole::Code,
                    })
                    .color(if bright {
                        TextColor::Default
                    } else {
                        TextColor::Muted
                    })
                    .truncate(),
            ),
        )
        .when_some(entry.model.clone(), |el, model| {
            el.child(
                div().flex_none().max_w(rems(9.)).child(
                    Label::new(model)
                        .role(TextRole::Caption)
                        .color(TextColor::Muted)
                        .truncate(),
                ),
            )
        })
        .child(
            h_flex()
                .flex_none()
                .min_w(rems(2.25))
                .justify_end()
                .child(if live {
                    ConfirmButton::new(
                        format!("activity-{kind}-stop-{}", entry.id),
                        IconName::Square,
                        format!("Stop {}", entry.name),
                        move |window, cx| stop(stop_id.clone(), window, cx),
                    )
                    .in_place_of(group, end)
                    .into_any_element()
                } else {
                    end.into_any_element()
                }),
        )
        .into_any_element()
}

/// One section's rows, scrolling, and their height.
fn work_list(
    section: Section,
    model: &HeaderModel,
    actions: &HeaderActions,
    cx: &App,
) -> (gpui::Rems, AnyElement) {
    let entries = model.entries(section);
    let (shown, folded) = fold(entries, |entry| entry.viewed || entry.state.live());
    let visible = if model.show_folded { entries } else { shown };
    let mut rows: Vec<_> = visible
        .iter()
        .enumerate()
        .map(|(ix, entry)| work_row(section, ix, entry, actions, cx))
        .collect();
    if !folded.is_empty() {
        rows.push(older_toggle(folded.len(), model.show_folded, actions));
    }
    // The rows and the list's padding.
    let height = (rows.len() as f32 * ROW.height().0 + 0.5).min(LIST_HEIGHT);
    let name = match section {
        Section::Agents => "Agents",
        Section::Commands => "Commands",
    };
    let list = v_flex()
        .id(SharedString::from(format!("{name}-rows")))
        .role(Role::List)
        .aria_label(name)
        .size_full()
        .overflow_y_scroll()
        .p_1()
        .children(rows)
        .into_any_element();
    (rems(height), list)
}

// --- the capsule -------------------------------------------------------------

/// The closed capsule's look, for a strip that has only some of its segments
/// (the transcript fixture).
pub(crate) fn capsule_frame(cx: &App) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id("activity-island")
        .role(Role::Group)
        .aria_label("Conversation activity and navigation")
        .flex_none()
        .h(CHIP.height())
        .rounded(radius::MD)
        .bg(cx.theme().colors.element.background)
        .overflow_hidden()
}

/// One part of the bar, as high as it.
fn segment(
    id: &'static str,
    name: impl Into<SharedString>,
    cx: &App,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let c = cx.theme().colors.clone();
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(name.into())
        .relative()
        .h_full()
        .justify_center()
        .rounded(radius::MD)
        .border_1()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(move |st| st.border_color(c.border.focused))
        .on_click(move |_, window, cx| on_click(window, cx))
}

/// A square segment with one icon (Back to lead, Jump to latest).
fn icon_segment(
    id: &'static str,
    icon: IconName,
    name: &'static str,
    cx: &App,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover = cx.theme().colors.ghost.hover;
    segment(id, name, cx, on_click)
        .w(CHIP.height())
        .hover(move |st| st.bg(hover))
        .tooltip(Tooltip::text(name))
        .child(
            Icon::new(icon)
                .size(IconSize::Small)
                .color(TextColor::Default),
        )
        .into_any_element()
}

/// Records where its parent is.
fn place(slot: Place) -> impl IntoElement {
    canvas(move |bounds, _, _| slot.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .inset_0()
}

/// A section's count, and while the list is open its label too: then it is
/// one of the list's tabs.
fn tab(section: Section, model: &HeaderModel, actions: &HeaderActions, cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let entries = model.entries(section);
    let running = entries.iter().filter(|e| e.state.live()).count();
    let failed = entries.iter().any(|e| e.state.failed());
    let open = model.open.is_some();
    let selected = model.open == Some(section);
    let (id, label, icon) = match section {
        Section::Agents => ("activity-agents", "Agents", IconName::Bot),
        Section::Commands => ("activity-commands", "Commands", IconName::Terminal),
    };
    let name = format!("{label}: {running} running, {} retained", entries.len());
    let toggle = actions.toggle.clone();
    let count = if running > 0 { running } else { entries.len() };
    segment(id, name, cx, move |window, cx| toggle(section, window, cx))
        .aria_expanded(selected)
        .flex_auto()
        .px_1p5()
        .gap_1()
        .text_role(TextRole::Caption)
        .text_color(if open && !selected {
            c.text.muted
        } else {
            c.text.default
        })
        .hover(move |st| {
            let st = st.text_color(c.text.default);
            if open { st } else { st.bg(c.ghost.hover) }
        })
        .child(place(
            model.layout.tabs[(section == Section::Commands) as usize].clone(),
        ))
        .child(if running > 0 {
            live_glyph(section, rems(0.375), IconSize::XSmall)
        } else {
            Icon::new(icon)
                .size(IconSize::XSmall)
                .color(TextColor::Muted)
                .into_any_element()
        })
        .when(open, |el| el.child(label))
        .child(
            Label::new(count.to_string())
                .role(TextRole::Caption)
                .color(TextColor::Muted),
        )
        .when(failed, |el| el.child(StatusDot::new(Tone::Destructive)))
        .into_any_element()
}

/// The selected tab's fill, sliding from one tab to the other.
fn highlight(
    model: &HeaderModel,
    section: Section,
    window: &mut Window,
    cx: &App,
) -> Option<AnyElement> {
    let layout = &model.layout;
    let target = (section == Section::Commands) as usize;
    let mut slide = layout.slide.borrow_mut();
    if model.open.is_none() {
        *slide = Tween::at(target as f32);
        return None;
    }
    let now = cx.background_executor().now();
    let frame = slide.frame(
        now,
        target as f32,
        BAR_GROW,
        EMPHASIZED_OUT,
        cx.reduce_motion(),
    );
    if frame.animating {
        window.request_animation_frame();
    }
    let bar = layout.bar.get()?;
    let to = layout.tabs[target].get()?;
    // With one section there is nowhere to slide from.
    let (from, share) = match model.agents.is_empty() || model.commands.is_empty() {
        true => (to, 1.),
        false => (
            layout.tabs[1 - target].get().unwrap_or(to),
            1. - (frame.value - target as f32).abs(),
        ),
    };
    let left = from.left() + (to.left() - from.left()) * share - bar.left();
    let width = from.size.width + (to.size.width - from.size.width) * share;
    let inset = px(2.);
    Some(
        div()
            .absolute()
            .top(inset)
            .bottom(inset)
            .left(left + inset)
            .w(width - inset * 2.)
            .rounded(radius::MD)
            .bg(cx.theme().colors.ghost.selected)
            .into_any_element(),
    )
}

/// The capsule: Back to lead, the two counts and Jump to latest. Back and
/// Jump to latest slide in and out from their edge.
fn render_island(
    model: &HeaderModel,
    actions: &HeaderActions,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    if !model.has_island() {
        return None;
    }
    let divider = cx.theme().colors.border.default;
    // The list that opened last stays while the capsule closes.
    let layout = &model.layout;
    if model.open.is_some() {
        layout.section.set(model.open);
    }
    let section = layout
        .section
        .get()
        .filter(|section| !model.entries(*section).is_empty());
    let mut bar = h_flex()
        .relative()
        .size_full()
        .child(place(layout.bar.clone()));
    if let Some(section) = section {
        bar = bar.children(highlight(model, section, window, cx));
    }
    if let Some(lead) = model.lead.clone() {
        let open = actions.open_agent.clone();
        bar = bar.child(EdgeSlide {
            id: "activity-back-edge".into(),
            present: true,
            width: CHIP.height() + rems(1. / 16.),
            on_exited: None,
            child: h_flex()
                .flex_none()
                .h_full()
                .border_r_1()
                .border_color(divider)
                .child(icon_segment(
                    "activity-back",
                    IconName::ArrowLeft,
                    "Back to lead",
                    cx,
                    move |window, cx| open(lead.clone(), window, cx),
                ))
                .into_any_element(),
        });
    }
    for section in [Section::Agents, Section::Commands] {
        if !model.entries(section).is_empty() {
            bar = bar.child(tab(section, model, actions, cx));
        }
    }
    if let Some((latest, shown)) = &model.latest {
        let alone = model.agents.is_empty() && model.commands.is_empty();
        bar = bar.child(latest_capsule_segment(
            latest,
            *shown,
            !alone,
            actions.latest_exited.clone(),
            cx,
        ));
    }
    let dismiss = actions.dismiss.clone();
    let row = layout.row.get();
    let width = row.map_or(LIST_WIDTH, |row| (row / window.rem_size()).min(LIST_WIDTH));
    let mut capsule = ExpandingBar::new("activity-capsule")
        .open(model.open.is_some())
        .width(rems(width))
        .on_dismiss(move |window, cx| dismiss(window, cx))
        .child(bar);
    if let Some(section) = section {
        let (height, list) = work_list(section, model, actions, cx);
        capsule = capsule.content(height, move |_, _| list);
    }
    Some(
        div()
            .id("activity-island")
            .role(Role::Group)
            .aria_label("Conversation activity and navigation")
            .flex_none()
            .child(capsule)
            .into_any_element(),
    )
}

/// The capsule's "Jump to latest" segment, sliding in from the end.
pub(crate) fn latest_capsule_segment(
    latest: &Entity<LatestLink>,
    shown: bool,
    divider: bool,
    on_exited: Callback,
    cx: &App,
) -> AnyElement {
    let latest = latest.downgrade();
    EdgeSlide {
        id: "jump-to-latest-edge".into(),
        present: shown,
        width: CHIP.height() + rems(1. / 16.),
        on_exited: Some(on_exited),
        child: h_flex()
            .flex_none()
            .h_full()
            .when(divider, |el| {
                el.border_l_1()
                    .border_color(cx.theme().colors.border.default)
            })
            .child(icon_segment(
                "jump-to-latest",
                IconName::ArrowDown,
                "Jump to latest",
                cx,
                move |_, cx| {
                    if let Some(latest) = latest.upgrade() {
                        latest.update(cx, |latest, cx| latest.jump(cx));
                    }
                },
            ))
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
            .h_full()
            .w(rems(self.width.0 * frame.value))
            .overflow_hidden()
            .opacity((frame.value * 20.).min(1.))
            .child(self.child)
    }
}

#[cfg(test)]
#[path = "tests/island.rs"]
mod tests;
