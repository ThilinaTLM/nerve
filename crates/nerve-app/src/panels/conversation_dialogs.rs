//! The Conversations panel's forms: renaming a conversation (a popover on
//! its row) and cleaning up a project's conversations (a dialog), as in the
//! web app's `RenameConversationPopover` and `PruneConversationsDialog`.

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::text_area::{NavKey, TextArea, TextAreaEvent};

use crate::conversation_list::{self as model, Prune};
use crate::hub::Hub;

/// `CONVERSATION_TITLE_MAX_LENGTH` in the contracts.
const TITLE_MAX_CHARS: usize = 200;

pub enum RenameEvent {
    Save(String),
    Cancel,
}

/// The title editor in the rename popover. Titles are one line: Enter
/// saves, line breaks become spaces, and the field wraps long titles.
pub struct RenameForm {
    input: Entity<TextArea>,
    initial: String,
    /// The field takes focus when it first renders: the popover waits for
    /// its row's bounds, and the workspace takes focus back from a field
    /// that is not on screen.
    focused: bool,
    _subscription: Subscription,
}

impl EventEmitter<RenameEvent> for RenameForm {}

impl RenameForm {
    pub fn new(title: &str, cx: &mut Context<Self>) -> Self {
        let initial = model::plain_title(title);
        let input = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .placeholder("Conversation title")
                .single_line(true);
            area.set_intercept_navigation(true);
            area.load_document(initial.clone(), cx);
            area.select_all_text(cx);
            area
        });
        let subscription = cx.subscribe(&input, |this, _, e: &TextAreaEvent, cx| match e {
            TextAreaEvent::Changed => cx.notify(),
            TextAreaEvent::Navigate(NavKey::Enter) | TextAreaEvent::Submit => this.save(cx),
            TextAreaEvent::Navigate(NavKey::Escape) => cx.emit(RenameEvent::Cancel),
            _ => {}
        });
        Self {
            input,
            initial,
            focused: false,
            _subscription: subscription,
        }
    }

    /// The trimmed title, when it can be saved.
    fn value(&self, cx: &App) -> Result<String, Option<&'static str>> {
        let value = self.input.read(cx).text().trim().to_string();
        if value.chars().count() > TITLE_MAX_CHARS {
            Err(Some("Titles can be up to 200 characters."))
        } else if value.is_empty() || value == self.initial {
            Err(None)
        } else {
            Ok(value)
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Ok(value) = self.value(cx) {
            cx.emit(RenameEvent::Save(value));
        }
    }
}

impl Focusable for RenameForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for RenameForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if !self.focused {
            self.focused = true;
            let input = self.input.focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&input, cx));
        }
        let value = self.value(cx);
        let error = value.as_ref().err().copied().flatten();
        v_flex()
            .w(rems(20.))
            .p_2()
            .gap_2()
            .child(
                div()
                    .text_role(TextRole::Ui)
                    .font_weight(FontWeight::MEDIUM)
                    .child("Rename conversation"),
            )
            .child(TextInput::new(&self.input).max_lines(4.).error(error))
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("rename-cancel", "Cancel")
                            .size(ControlSize::Small)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(RenameEvent::Cancel))),
                    )
                    .child(
                        Button::new("rename-save", "Rename")
                            .style(ButtonStyle::Solid)
                            .size(ControlSize::Small)
                            .disabled(value.is_err())
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
    }
}

/// Deletes many of a project's conversations at once.
pub struct CleanUpDialog {
    focus: FocusHandle,
    hub: Entity<Hub>,
    project_id: String,
    project_label: String,
    strategy: SharedString,
    older_than_days: SharedString,
    keep_latest: SharedString,
}

const STRATEGIES: [(&str, &str, &str); 3] = [
    (
        "olderThanDays",
        "By age",
        "Remove conversations not updated within the selected window.",
    ),
    (
        "keepLatest",
        "By count",
        "Keep the most recent conversations and remove the rest.",
    ),
    (
        "completed",
        "Completed",
        "Remove all conversations marked done.",
    ),
];
const AGES: [u32; 7] = [1, 2, 3, 7, 14, 30, 90];
const KEEPS: [u32; 5] = [5, 10, 20, 50, 100];

impl CleanUpDialog {
    pub fn open(hub: Entity<Hub>, project_id: String, window: &mut Window, cx: &mut App) {
        let project_label = hub
            .read(cx)
            .project(&project_id, cx)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let view = cx.new(|cx| CleanUpDialog {
            focus: cx.focus_handle(),
            hub,
            project_id,
            project_label,
            strategy: "olderThanDays".into(),
            older_than_days: "7".into(),
            keep_latest: "20".into(),
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }

    fn prune(&self) -> Prune {
        match self.strategy.as_ref() {
            "keepLatest" => Prune::KeepLatest(self.keep_latest.parse().unwrap_or(20)),
            "completed" => Prune::Completed,
            _ => Prune::OlderThanDays(self.older_than_days.parse().unwrap_or(7)),
        }
    }

    fn conversations<'a>(&self, cx: &'a App) -> &'a [nerve_client::contracts::ConversationSummary] {
        self.hub.read(cx).conversations(&self.project_id, cx)
    }
}

impl Focusable for CleanUpDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CleanUpDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let total = self.conversations(cx).len();
        let ids = model::prune_candidates(self.conversations(cx), self.prune());
        let remove = ids.len();
        let this = cx.entity().downgrade();
        let set = |field: fn(&mut CleanUpDialog) -> &mut SharedString| {
            let this = this.clone();
            move |value: &SharedString, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |d, cx| {
                    *field(d) = value.clone();
                    cx.notify();
                });
            }
        };
        let select = match self.strategy.as_ref() {
            "olderThanDays" => Some((
                "Age",
                Select::new(
                    "cleanup-age",
                    "Age window",
                    AGES.iter()
                        .map(|d| {
                            let plural = if *d == 1 { "day" } else { "days" };
                            (
                                SharedString::from(d.to_string()),
                                SharedString::from(format!("Older than {d} {plural}")),
                            )
                        })
                        .collect(),
                    self.older_than_days.clone(),
                )
                .on_change(set(|d| &mut d.older_than_days)),
            )),
            "keepLatest" => Some((
                "Count",
                Select::new(
                    "cleanup-keep",
                    "Conversations to keep",
                    KEEPS
                        .iter()
                        .map(|n| {
                            (
                                SharedString::from(n.to_string()),
                                SharedString::from(format!("Keep the latest {n}")),
                            )
                        })
                        .collect(),
                    self.keep_latest.clone(),
                )
                .on_change(set(|d| &mut d.keep_latest)),
            )),
            _ => None,
        };
        let c = cx.theme().colors.clone();
        let hub = self.hub.clone();
        DialogShell::new("cleanup-dialog", &self.focus, "Clean up conversations")
            .size(DialogSize::Small)
            .when(!self.project_label.is_empty(), |d| {
                d.context(self.project_label.clone())
            })
            .child(
                // The rows bleed by their padding and border, so the radios
                // start at the title's edge.
                div().mx(rems(-0.5625)).child(RadioGroup::new(
                    "cleanup-strategy",
                    "Cleanup strategy",
                    STRATEGIES
                        .iter()
                        .map(|(value, label, detail)| RadioOption::new(*value, *label).detail(*detail))
                        .collect(),
                    self.strategy.clone(),
                )
                .on_change(set(|d| &mut d.strategy))),
            )
            .when_some(select, |d, (label, select)| {
                d.child(FormField::new(label).control(select.full_width()))
            })
            .child(
                div()
                    .text_color(c.text.muted)
                    .child(format!(
                        "Removes up to {remove} of {total} conversation{}. Active conversations are skipped.",
                        if total == 1 { "" } else { "s" }
                    )),
            )
            .footer(
                Button::new("cleanup-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("cleanup-confirm", "Clean up")
                    .style(ButtonStyle::Destructive)
                    .disabled(remove == 0)
                    .on_click(move |_, window, cx| {
                        let ids = ids.clone();
                        hub.update(cx, |s, cx| s.delete_conversations(ids, cx));
                        ModalLayer::close(window, cx);
                    }),
            )
    }
}
