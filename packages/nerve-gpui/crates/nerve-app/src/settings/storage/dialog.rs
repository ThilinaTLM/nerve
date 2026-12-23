//! "Clean up storage": what to remove, and a second step before conversations
//! are deleted (the web's `StorageCleanupDialog`).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Toggled, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{StorageCleanupTarget as Target, StorageCleanupTargetUsage};
use nerve_ui::components::{
    Callout, Checkbox, DialogShell, DialogSize, ModalLayer, ModalOptions, TextInput,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use nerve_ui::theme::Tone;
use serde_json::Value;

use super::cleanup::Selection;
use super::format::format_bytes;

/// Gets the `storage.cleanup` parameters the user confirmed.
pub type Start = Rc<dyn Fn(Value, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Logs,
    Disposable,
    History,
}

impl Group {
    const ALL: [Group; 3] = [Group::Logs, Group::Disposable, Group::History];

    fn head(self) -> (&'static str, &'static str) {
        match self {
            Group::Logs => ("Logs", "Diagnostic history that conversations do not need."),
            Group::Disposable => (
                "Disposable data",
                "Generated output Nerve can work without.",
            ),
            Group::History => ("History", "Conversations and their messages, permanently."),
        }
    }

    fn targets(self) -> &'static [Target] {
        match self {
            Group::Logs => &[Target::DatedLogs, Target::RotatedEventLog],
            Group::Disposable => &[Target::CrashReports, Target::Cache, Target::Tmp],
            Group::History => &[Target::Conversations],
        }
    }
}

fn choice(target: Target) -> (&'static str, &'static str) {
    match target {
        Target::Conversations => ("Old conversations", "Not updated in this many days"),
        Target::DatedLogs => ("Dated log files", "Application and desktop logs"),
        Target::RotatedEventLog => ("Rotated event log", "The older retained event generation"),
        Target::CrashReports => ("Crash and Node reports", "Diagnostic reports"),
        Target::Cache => ("Cache", "Cached data"),
        Target::Tmp => ("Temporary files", "Scratch files"),
    }
}

pub struct CleanupDialog {
    focus: FocusHandle,
    pub(super) selection: Selection,
    usage: Vec<StorageCleanupTargetUsage>,
    open: Vec<Group>,
    conversation_days: Entity<TextArea>,
    log_days: Entity<TextArea>,
    /// Asking before conversations are deleted.
    pub(super) confirming: bool,
    on_start: Start,
    _subscriptions: [Subscription; 2],
}

fn days_input(name: &'static str, days: &str, cx: &mut Context<CleanupDialog>) -> Entity<TextArea> {
    cx.new(|cx| {
        let mut input = TextArea::new(cx)
            .single_line(true)
            .accessible_name(name)
            .tab_stop();
        input.set_text(days, cx);
        input
    })
}

impl CleanupDialog {
    /// With a `preset` only that target is selected, else the recommended set.
    pub fn open(
        preset: Option<Target>,
        usage: Vec<StorageCleanupTargetUsage>,
        on_start: Start,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| Self::new(preset, usage, on_start, cx));
        let focus = view.read(cx).focus.clone();
        ModalLayer::open(view, ModalOptions::default(), window, cx);
        window.focus(&focus, cx);
    }

    pub(super) fn new(
        preset: Option<Target>,
        usage: Vec<StorageCleanupTargetUsage>,
        on_start: Start,
        cx: &mut Context<Self>,
    ) -> Self {
        let selection = preset.map_or_else(Selection::recommended, Selection::only);
        let open = Group::ALL
            .into_iter()
            .filter(|g| g.targets().iter().any(|t| selection.has(*t)))
            .collect();
        let conversation_days =
            days_input("Conversation age in days", &selection.conversation_days, cx);
        let log_days = days_input("Log age in days", &selection.log_days, cx);
        let subscriptions = [
            cx.observe(&conversation_days, |this, input, cx| {
                this.selection.conversation_days = input.read(cx).text().to_string();
                cx.notify();
            }),
            cx.observe(&log_days, |this, input, cx| {
                this.selection.log_days = input.read(cx).text().to_string();
                cx.notify();
            }),
        ];
        Self {
            focus: cx.focus_handle(),
            selection,
            usage,
            open,
            conversation_days,
            log_days,
            confirming: false,
            on_start,
            _subscriptions: subscriptions,
        }
    }

    fn footprint_of(&self, target: Target) -> String {
        match self.usage.iter().find(|u| u.target == target) {
            Some(u) => {
                let prefix = if u.estimate.to_string() == "exact" {
                    ""
                } else {
                    "Up to "
                };
                format!("{prefix}{}", format_bytes(u.bytes))
            }
            None => "Not measured".into(),
        }
    }

    /// "Clean up": only deleting history asks twice. True when the dialog is
    /// done.
    pub(super) fn review(&mut self, cx: &mut Context<Self>) -> bool {
        if self.selection.has(Target::Conversations) && !self.confirming {
            if self.selection.request().is_some() {
                self.confirming = true;
                cx.notify();
            }
            return false;
        }
        match self.selection.request() {
            Some(request) => {
                (self.on_start)(request, cx);
                true
            }
            None => false,
        }
    }

    /// What the second step lists, one line per selected item.
    pub(super) fn deletions(&self) -> Vec<String> {
        self.selection
            .targets()
            .map(|target| {
                let name = choice(target).0;
                let days = |typed: &str| typed.trim().to_string();
                match target {
                    Target::Conversations => format!(
                        "{name} not updated in {} days, with their messages",
                        days(&self.selection.conversation_days)
                    ),
                    Target::DatedLogs => {
                        format!("{name} older than {} days", days(&self.selection.log_days))
                    }
                    _ => name.to_string(),
                }
            })
            .collect()
    }

    fn row(&self, target: Target, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let (title, description) = choice(target);
        let checked = self.selection.has(target);
        let days = match target {
            Target::Conversations => Some(&self.conversation_days),
            Target::DatedLogs => Some(&self.log_days),
            _ => None,
        };
        h_flex()
            .items_start()
            .gap_2()
            .px_2()
            .py_1p5()
            .when(checked, |el| el.bg(c.ghost.selected))
            .child(
                h_flex()
                    .id(SharedString::from(format!("cleanup-{target}")))
                    .role(Role::CheckBox)
                    .aria_label(title)
                    .aria_toggled(if checked {
                        Toggled::True
                    } else {
                        Toggled::False
                    })
                    .tab_index(0)
                    .flex_1()
                    .min_w_0()
                    .items_start()
                    .gap_2()
                    .cursor_pointer()
                    .rounded(radius::SM)
                    .focus_visible(|s| s.bg(c.ghost.hover))
                    .child(Checkbox::new(checked))
                    .child(
                        v_flex().flex_1().min_w_0().child(title).child(
                            div()
                                .text_role(TextRole::Caption)
                                .text_color(c.text.muted)
                                .child(format!("{description} · {}", self.footprint_of(target))),
                        ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selection.toggle(target);
                        cx.notify();
                    })),
            )
            .children(days.map(|input| {
                // Unselected ages are not sent; the field stays editable.
                h_flex()
                    .flex_none()
                    .gap_1p5()
                    .when(!checked, |el| el.opacity(0.5))
                    .child(div().w(rems(4.)).child(TextInput::new(input)))
                    .child(div().text_color(c.text.muted).child("days"))
            }))
    }

    fn group(&self, group: Group, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let (title, description) = group.head();
        let open = self.open.contains(&group);
        let selected = group
            .targets()
            .iter()
            .filter(|t| self.selection.has(**t))
            .count();
        let head = h_flex()
            .id(title)
            .role(Role::Button)
            .aria_label(title)
            .aria_expanded(open)
            .tab_index(0)
            .w_full()
            .gap_1p5()
            .py_1()
            .cursor_pointer()
            .rounded(radius::SM)
            .focus_visible(|s| s.bg(c.ghost.hover))
            .child(
                Icon::new(if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(IconSize::Small)
                .color(TextColor::Muted),
            )
            .child(
                v_flex().flex_1().min_w_0().child(title).child(
                    div()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(description),
                ),
            )
            .when(selected > 0, |el| {
                el.child(
                    div()
                        .flex_none()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(format!("{selected} selected")),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                match this.open.iter().position(|g| *g == group) {
                    Some(ix) => {
                        this.open.remove(ix);
                    }
                    None => this.open.push(group),
                }
                cx.notify();
            }));
        v_flex().w_full().child(head).when(open, |el| {
            el.child(
                v_flex()
                    .w_full()
                    .overflow_hidden()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(c.border.variant)
                    .children(group.targets().iter().enumerate().map(|(ix, t)| {
                        div()
                            .w_full()
                            .when(ix > 0, |el| el.border_t_1().border_color(c.border.variant))
                            .child(self.row(*t, cx))
                    })),
            )
        })
    }

    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        for (input, days) in [
            (&self.conversation_days, &selection.conversation_days),
            (&self.log_days, &selection.log_days),
        ] {
            input.update(cx, |input, cx| input.set_text(days, cx));
        }
        self.selection = selection;
        cx.notify();
    }

    fn confirm_step(&mut self, cx: &mut Context<Self>) -> DialogShell {
        DialogShell::new("cleanup-dialog", &self.focus, "Delete old conversations?")
            .size(DialogSize::Small)
            .description("This cannot be undone. Cleaning up deletes:")
            .child(
                v_flex()
                    .gap_1()
                    .children(self.deletions().into_iter().map(|line| {
                        h_flex()
                            .items_start()
                            .gap_1p5()
                            .child("•")
                            .child(div().flex_1().min_w_0().child(line))
                    })),
            )
            .footer(
                Button::new("cleanup-back", "Back")
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.confirming = false;
                        window.focus(&this.focus, cx);
                        cx.notify();
                    })),
            )
            .footer(
                Button::new("cleanup-confirm", "Delete and clean up")
                    .style(ButtonStyle::Destructive)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.review(cx) {
                            ModalLayer::close(window, cx);
                        }
                    })),
            )
    }
}

impl Focusable for CleanupDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CleanupDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if self.confirming {
            return self.confirm_step(cx);
        }
        let c = cx.theme().colors.clone();
        let error = self.selection.error();
        let usable = self.selection.request().is_some();
        let (bytes, up_to) = self.selection.footprint(&self.usage);
        let total = if self.selection.targets().next().is_none() {
            "Nothing selected".to_string()
        } else {
            let prefix = if up_to { "up to " } else { "" };
            format!("Frees {prefix}{}", format_bytes(bytes))
        };
        let preset = |id: &'static str, label: &'static str, style: ButtonStyle| {
            Button::new(id, label).style(style).size(ControlSize::Small)
        };
        let body = v_flex()
            .gap_2()
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_1p5()
                    .child(
                        preset("cleanup-recommended", "Recommended", ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.select(Selection::recommended(), cx)
                            })),
                    )
                    .child(
                        preset("cleanup-all", "Select all", ButtonStyle::Outlined).on_click(
                            cx.listener(|this, _, _, cx| {
                                let all = this.selection.all();
                                this.select(all, cx)
                            }),
                        ),
                    )
                    .child(
                        preset("cleanup-clear", "Clear", ButtonStyle::Ghost).on_click(
                            cx.listener(|this, _, _, cx| this.select(Selection::empty(), cx)),
                        ),
                    ),
            )
            .children(
                Group::ALL
                    .into_iter()
                    .map(|group| self.group(group, cx).into_any_element())
                    .collect::<Vec<_>>(),
            )
            .when_some(error, |el, error| {
                el.child(Callout::new("cleanup-error", Tone::Destructive, error))
            })
            .when(
                error.is_none() && self.selection.has(Target::Conversations),
                |el| {
                    el.child(Callout::new(
                        "cleanup-warning",
                        Tone::Warning,
                        "Deleted conversations cannot be recovered.",
                    ))
                },
            );
        DialogShell::new("cleanup-dialog", &self.focus, "Clean up storage")
            .size(DialogSize::Small)
            .description("Choose what to remove.")
            .child(body)
            .footer(div().mr_auto().text_color(c.text.muted).child(total))
            .footer(
                Button::new("cleanup-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("cleanup-start", "Clean up")
                    .icon(IconName::Trash2)
                    .style(ButtonStyle::Destructive)
                    .disabled(!usable)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.review(cx) {
                            ModalLayer::close(window, cx);
                        } else {
                            window.focus(&this.focus, cx);
                        }
                    })),
            )
    }
}
