//! What the composer says about the conversation's branches: the button that
//! opens them, and a strip above the card with the way back after a rewind or
//! a switch.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div,
};
use nerve_ui::platform::Platform;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::Composer;
use crate::hub::Hub;

impl Composer {
    /// Opens the branches of the conversation, with their number once there
    /// are several. A sub-agent has none; a narrow composer has room for it
    /// only when there is something to see.
    pub(super) fn render_history_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hub = self.hub.read(cx);
        if hub.viewing_agent(cx).is_some() {
            return None;
        }
        let id = self.conversation_id()?.to_string();
        let branches = hub.conversation(&id, cx)?.read(cx).branches.clone();
        let count = branches.map_or(1, |b| b.count());
        if self.compact && count < 2 {
            return None;
        }
        let keys = if Platform::current().is_mac() {
            "⇧⌘H"
        } else {
            "Ctrl+Shift+H"
        };
        Some(
            ButtonLike::new("composer-history", "History")
                .size(ControlSize::Large)
                .tooltip("History", Some(keys.into()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub
                        .update(cx, |hub, cx| hub.open_history(&id, None, cx));
                }))
                .child(
                    Icon::new(IconName::History)
                        .size(IconSize::Large)
                        .color(TextColor::Muted),
                )
                .when(count > 1, |el| {
                    el.child(
                        Label::new(count.to_string())
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                })
                .into_any_element(),
        )
    }

    /// After a switch or a rewind: what happened and the way back. It goes
    /// away with the next message.
    pub(super) fn render_branch_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.conversation_id()?.to_string();
        let hub = self.hub.read(cx);
        if self.resting || self.edit.is_some() || hub.viewing_agent(cx).is_some() {
            return None;
        }
        let conversation = hub.conversation(&id, cx)?;
        let conversation = conversation.read(cx);
        let transcript = conversation.transcript.read(cx).transcript();
        // A summary can lag behind the transcript, so ask both.
        if transcript.running() || hub.rewind_locked(&id, cx) {
            return None;
        }
        let switched = (conversation.switched.as_ref())
            .filter(|s| transcript.head() == Some(s.to.as_str()))
            .map(|s| s.from.clone());
        if let Some(from) = switched {
            let dismissed = id.clone();
            let back = self.strip_button("Switch back", cx, move |hub, cx| {
                hub.forget_switch(&id, cx);
                hub.select_head(id.clone(), Some(from.clone()), cx);
            });
            let dismiss = IconButton::new("composer-branch-dismiss", IconName::X, "Dismiss")
                .size(ControlSize::Small)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub
                        .update(cx, |hub, cx| hub.forget_switch(&dismissed, cx));
                }));
            return Some(strip(
                IconName::GitBranch,
                "Switched branch".into(),
                "Project files did not change".into(),
                h_flex().gap_1().child(back).child(dismiss),
                cx,
            ));
        }
        let aside = conversation.set_aside.clone()?;
        let (first, event) = aside.first.clone().unzip();
        let title = match (aside.branches, aside.messages) {
            (1, 0) => "The rest of the reply is set aside".to_string(),
            (1, 1) => "1 message set aside".to_string(),
            (1, messages) => format!("{messages} messages set aside"),
            (branches, _) => format!("{branches} branches continue from here"),
        };
        let detail = match aside.branches {
            1 => first.unwrap_or_default(),
            _ => "Send a message to start another".into(),
        };
        let action = if aside.branches == 1 {
            self.strip_button("Restore", cx, move |hub, cx| {
                hub.select_head(id.clone(), Some(aside.restore.clone()), cx);
            })
        } else {
            self.strip_button("Show graph", cx, move |hub, cx| {
                hub.open_history(&id, event.clone(), cx);
            })
        };
        Some(strip(IconName::Undo2, title.into(), detail, action, cx))
    }

    fn strip_button(
        &self,
        label: &'static str,
        cx: &mut Context<Self>,
        run: impl Fn(&mut Hub, &mut Context<Hub>) + 'static,
    ) -> Button {
        Button::new("composer-branch-action", label)
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .on_click(
                cx.listener(move |this, _, _, cx| this.hub.update(cx, |hub, cx| run(hub, cx))),
            )
    }
}

fn strip(
    icon: IconName,
    title: SharedString,
    detail: SharedString,
    actions: impl IntoElement,
    cx: &Context<Composer>,
) -> AnyElement {
    let c = &cx.theme().colors;
    // One line: the first of the message.
    let detail: SharedString = detail.lines().next().unwrap_or_default().to_string().into();
    h_flex()
        .id("composer-branch-strip")
        .role(Role::Status)
        .aria_label(title.clone())
        .w_full()
        .pl_3()
        .pr_1p5()
        .py_1()
        .gap_2()
        .rounded(radius::LG)
        .border_1()
        .border_dashed()
        .border_color(c.border.default)
        .child(
            Icon::new(icon)
                .size(IconSize::Small)
                .color(TextColor::Muted),
        )
        .child(div().flex_none().child(Label::new(title)))
        .child(
            div().flex_1().min_w_0().truncate().child(
                Label::new(detail)
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            ),
        )
        .child(actions)
        .into_any_element()
}
