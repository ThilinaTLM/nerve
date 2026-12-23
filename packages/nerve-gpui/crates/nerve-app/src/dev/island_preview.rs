//! The composer's header row (suggestions and the activity island) in each
//! state, over a stand-in composer card (`NERVE_GPUI_ISLAND_PREVIEW=1`), run
//! without a daemon. The buttons at the top switch the state; the island's
//! triggers and "Jump to latest" work as in the composer. "Toggle running"
//! shows the composer's Stop button growing in and out of the send cluster
//! ("Toggle stopping": its stopping state).

use std::rc::Rc;

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, rems, size,
};
use gpui_platform::application;
use nerve_client::contracts::AsyncBashStatus;
use nerve_ui::prelude::*;
use nerve_ui::style::CONTENT_INSET;
use nerve_ui::{Assets, Theme, ThemeId};

use crate::views::composer::{
    AgentEntry, AgentState, CommandEntry, HeaderActions, HeaderLayout, HeaderModel, Section,
    SuggestionEntry, render_header, stop_button,
};
use crate::views::transcript::LatestLink;

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Empty,
    Suggestions,
    Activity,
    All,
    Many,
    SubAgent,
    /// Only "Jump to latest".
    Latest,
}

const STATES: [(State, &str); 7] = [
    (State::Empty, "Empty"),
    (State::Suggestions, "Suggestions"),
    (State::Activity, "Activity"),
    (State::All, "All"),
    (State::Many, "Many"),
    (State::SubAgent, "Sub-agent"),
    (State::Latest, "Latest only"),
];

pub fn run(theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            log::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        // Tab, Escape and the popovers' keys as in the workspace.
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        crate::actions::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_, cx| cx.new(Preview::new),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

struct Preview {
    state: State,
    open: Option<Section>,
    show_folded: bool,
    latest: Entity<LatestLink>,
    latest_mounted: bool,
    layout: Rc<HeaderLayout>,
    log: Option<String>,
    running: bool,
    stopping: bool,
    stop_mounted: bool,
}

impl Preview {
    fn new(cx: &mut Context<Self>) -> Self {
        let state = match std::env::var("NERVE_GPUI_ISLAND_STATE").as_deref() {
            Ok("suggestions") => State::Suggestions,
            Ok("activity") => State::Activity,
            Ok("all") => State::All,
            Ok("many") => State::Many,
            Ok("subagent") => State::SubAgent,
            Ok("empty") => State::Empty,
            Ok("latest") => State::Latest,
            _ => State::All,
        };
        let latest = cx.new(|_| LatestLink::default());
        cx.observe(&latest, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            state,
            open: None,
            show_folded: false,
            latest,
            latest_mounted: false,
            layout: Default::default(),
            log: None,
            running: false,
            stopping: false,
            stop_mounted: false,
        };
        this.set_state(state, cx);
        this
    }

    fn set_state(&mut self, state: State, cx: &mut Context<Self>) {
        self.state = state;
        self.open = None;
        self.show_folded = false;
        let shown = matches!(
            state,
            State::All | State::Many | State::SubAgent | State::Latest
        );
        self.latest.update(cx, |l, cx| l.set_shown(shown, cx));
        cx.notify();
    }

    fn model(&mut self, cx: &mut Context<Self>) -> HeaderModel {
        let shown = self.latest.read(cx).shown();
        self.latest_mounted |= shown;
        let suggestion = |label: &str, icon: IconName| SuggestionEntry {
            label: label.to_string().into(),
            prompt: format!("{label} (prompt)"),
            icon,
            detail: "What the suggestion does.".into(),
        };
        let base = vec![
            suggestion("Commit 3 changes", IconName::GitCommit),
            suggestion("Create a PR", IconName::GitPullRequest),
        ];
        let many = vec![
            suggestion("Commit 12 changes", IconName::GitCommit),
            suggestion("Create a PR", IconName::GitPullRequest),
            suggestion("Review changes", IconName::Eye),
            suggestion("Fix failing checks", IconName::Wrench),
            suggestion("Update the changelog for this release", IconName::Lightbulb),
            suggestion("Write tests", IconName::Lightbulb),
            suggestion("Explain the diff", IconName::Lightbulb),
        ];
        let agent = |id: &str, name: &str, profile: Option<&str>, state: AgentState| AgentEntry {
            id: id.into(),
            name: name.to_string().into(),
            profile: profile.map(|p| p.to_string().into()),
            state,
            viewed: false,
        };
        let command =
            |id: &str, cmd: &str, status: AsyncBashStatus, exit: Option<i64>| CommandEntry {
                id: id.into(),
                command: cmd.to_string().into(),
                status,
                exit_code: exit,
            };
        let agents = vec![
            agent(
                "a1",
                "Review the auth module",
                Some("reviewer"),
                AgentState::Working,
            ),
            agent("a2", "Write migration tests", None, AgentState::Working),
            agent(
                "a3",
                "Explore the repository layout",
                Some("explorer"),
                AgentState::Idle,
            ),
        ];
        let commands = vec![
            command(
                "c1",
                "pnpm test --filter api",
                AsyncBashStatus::Completed,
                Some(0),
            ),
            command(
                "c2",
                "cargo clippy --all-targets -- -D warnings",
                AsyncBashStatus::Completed,
                Some(1),
            ),
            command(
                "c3",
                "git fetch origin && git status",
                AsyncBashStatus::Completed,
                Some(0),
            ),
        ];
        let mut many_agents = agents.clone();
        many_agents.insert(
            0,
            agent(
                "a0",
                "Answer the API design question",
                None,
                AgentState::NeedsYou,
            ),
        );
        for i in 4..11 {
            many_agents.push(agent(
                &format!("a{i}"),
                &format!("Earlier research task {i}"),
                Some("explorer"),
                AgentState::Idle,
            ));
        }
        let mut many_commands = commands.clone();
        many_commands.insert(
            0,
            command("c0", "pnpm dev --slot 4", AsyncBashStatus::Running, None),
        );
        let (suggestions, agents, commands, lead) = match self.state {
            State::Empty | State::Latest => (vec![], vec![], vec![], None),
            State::Suggestions => (base, vec![], vec![], None),
            State::Activity => (vec![], agents, commands, None),
            State::All => (base, agents, commands, None),
            State::Many => (many, many_agents, many_commands, None),
            State::SubAgent => {
                let mut team = agents;
                team[1].viewed = true;
                (vec![], team, vec![], Some("lead".to_string()))
            }
        };
        HeaderModel {
            suggestions,
            suggestions_enabled: true,
            busy: false,
            agents,
            commands,
            lead,
            open: self.open,
            show_folded: self.show_folded,
            latest: self.latest_mounted.then(|| (self.latest.clone(), shown)),
            layout: self.layout.clone(),
        }
    }

    fn actions(&self, cx: &Context<Self>) -> HeaderActions {
        let this = cx.weak_entity();
        let log = |what: &'static str| {
            let this = this.clone();
            Rc::new(move |id: String, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.log = Some(format!("{what}: {id}"));
                    cx.notify();
                });
            }) as Rc<dyn Fn(String, &mut Window, &mut App)>
        };
        let plain = |f: fn(&mut Preview, &mut Context<Preview>)| {
            let this = this.clone();
            Rc::new(move |_: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    f(this, cx);
                    cx.notify();
                });
            }) as Rc<dyn Fn(&mut Window, &mut App)>
        };
        let toggle = {
            let this = this.clone();
            Rc::new(move |section: Section, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.open = (this.open != Some(section)).then_some(section);
                    this.show_folded = false;
                    cx.notify();
                });
            })
        };
        HeaderActions {
            toggle,
            dismiss: plain(|this, _| this.open = None),
            toggle_folded: plain(|this, _| this.show_folded = !this.show_folded),
            open_agent: log("open"),
            open_command: log("open command"),
            stop_command: log("stop"),
            send: log("send"),
            draft: log("draft"),
            latest_exited: plain(|this, _| this.latest_mounted = false),
            relayout: plain(|_, _| {}),
        }
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let model = self.model(cx);
        let actions = self.actions(cx);
        let header = render_header(&model, &actions, window, cx);
        let controls = h_flex()
            .flex_wrap()
            .gap_1()
            .p_2()
            .bg(c.surface.chrome)
            .border_b_1()
            .border_color(c.border.default)
            .children(STATES.iter().map(|(state, name)| {
                let state = *state;
                Button::new(SharedString::from(format!("state-{name}")), *name)
                    .size(ControlSize::Small)
                    .selected(self.state == state)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_state(state, cx)))
            }))
            .child(div().w(rems(1.)))
            .child(
                Button::new("toggle-latest", "Toggle latest")
                    .size(ControlSize::Small)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let shown = !this.latest.read(cx).shown();
                        this.latest.update(cx, |l, cx| l.set_shown(shown, cx));
                    })),
            )
            .child(
                Button::new("toggle-running", "Toggle running")
                    .size(ControlSize::Small)
                    .selected(self.running)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.running = !this.running;
                        this.stopping = false;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("toggle-stopping", "Toggle stopping")
                    .size(ControlSize::Small)
                    .selected(self.stopping)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.stopping = !this.stopping;
                        cx.notify();
                    })),
            )
            .children(self.log.clone().map(|log| {
                Label::new(log)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted)
            }));
        let transcript = v_flex()
            .flex_1()
            .min_h_0()
            .px(CONTENT_INSET)
            .py_3()
            .gap_2()
            .text_role(TextRole::Body)
            .text_color(c.text.default)
            .child("I split the work: two sub-agents review the auth module and write the migration tests while I run the checks in the background.")
            .child(
                div()
                    .text_color(c.text.muted)
                    .child("The test run passed; clippy reported one warning in the importer. I'll fix it once the reviews come back."),
            );
        self.stop_mounted |= self.running;
        let stop = self.stop_mounted.then(|| {
            let this = cx.weak_entity();
            let exited = cx.weak_entity();
            stop_button(
                self.running,
                self.stopping,
                move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.log = Some("stop".into());
                        this.stopping = true;
                        cx.notify();
                    });
                },
                move |_, cx| {
                    let _ = exited.update(cx, |this, cx| {
                        this.stop_mounted = false;
                        cx.notify();
                    });
                },
                cx,
            )
        });
        let toolbar_button = |id: &'static str, icon: IconName| {
            IconButton::new(id, icon, id)
                .size(ControlSize::Large)
                .icon_size(IconSize::Large)
        };
        let card = v_flex()
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.card)
            .shadow_sm()
            .child(
                div()
                    .px_3()
                    .pt_2p5()
                    .pb_1p5()
                    .min_h(rems(5.75))
                    .text_role(TextRole::Body)
                    .text_color(c.text.placeholder)
                    .child("Queue a prompt for the next agent turn"),
            )
            .child(
                h_flex()
                    .px_1p5()
                    .pb_1p5()
                    .gap_0p5()
                    .child(toolbar_button("Attach", IconName::Paperclip))
                    .child(
                        Button::new("profile", "Coding")
                            .icon(IconName::Code)
                            .size(ControlSize::Large),
                    )
                    .child(div().flex_1())
                    .child(toolbar_button("Mic", IconName::Mic))
                    .children(stop)
                    .child(
                        IconButton::new("Send", IconName::ArrowUp, "Send")
                            .style(ButtonStyle::Solid)
                            .size(ControlSize::Large)
                            .icon_size(IconSize::Large),
                    ),
            );
        v_flex()
            .key_context("Workspace")
            .on_action(|_: &crate::actions::FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &crate::actions::FocusPrevious, window, cx| window.focus_prev(cx))
            .size_full()
            .font_family(nerve_ui::style::FONT_SANS)
            .bg(c.surface.editor)
            .child(controls)
            .child(transcript)
            .child(
                // The composer's spacing (`views/composer/mod.rs`).
                v_flex()
                    .w_full()
                    .px(CONTENT_INSET)
                    .py(rems(0.65))
                    .child(v_flex().w_full().gap(rems(0.55)).child(header).child(card)),
            )
    }
}
