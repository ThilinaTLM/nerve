//! The rows: a model, what uses it as chips, and what can be done with it.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{PageItem, PageList, PopoverPlacement};
use nerve_ui::prelude::*;

use super::page::{ModelsPage, Open};
use super::setup::{ListChange, Use, UseKind};
use crate::composer::settings::{ModelRef, provider_display_name};

/// More profiles than this that follow the default share one button.
const FOLLOWERS: usize = 3;

pub(super) fn use_icon(kind: UseKind) -> IconName {
    match kind {
        UseKind::Default => IconName::Star,
        UseKind::Lead => IconName::Bot,
        UseKind::Subagent => IconName::Users,
    }
}

impl ModelsPage {
    fn chip(&self, used: &Use, cx: &mut Context<Self>) -> AnyElement {
        let level = self.level(used).label();
        let detail = if used.model.is_none() {
            format!("{level} · follows default")
        } else {
            level.to_string()
        };
        let open = Open::Use(used.key.clone());
        let click = open.clone();
        let trigger = ButtonLike::new(
            SharedString::from(format!("model-use-{}", used.key)),
            format!("{}: {detail}", used.label),
        )
        .style(ButtonStyle::Soft)
        .size(ControlSize::Small)
        .selected(self.open.as_ref() == Some(&open))
        .disabled(self.locked(cx))
        .on_click(cx.listener(move |this, _, window, cx| this.toggle(click.clone(), window, cx)))
        .child(Icon::new(use_icon(used.kind)).size(IconSize::XSmall))
        .child(
            div()
                .min_w_0()
                .max_w(rems(11.))
                .child(Label::new(used.label.clone()).truncate()),
        )
        .child(Label::new(detail).color(TextColor::Muted));
        let id = format!("model-use-popover-{}", used.key);
        self.with_picker(open, id, trigger, PopoverPlacement::BelowStart, cx)
    }

    fn use_for(
        &self,
        model: &ModelRef,
        id: &str,
        unused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = Open::Assign(model.clone());
        let click = open.clone();
        let shown = matches!(
            &self.open,
            Some(Open::Assign(m) | Open::Level(m, _)) if m == model
        );
        let trigger = Button::new(SharedString::from(format!("use-for-{id}")), "Use for")
            .icon(IconName::Plus)
            .style(if unused {
                ButtonStyle::Outlined
            } else {
                ButtonStyle::Ghost
            })
            .size(ControlSize::Small)
            .selected(shown)
            .disabled(self.locked(cx))
            .on_click(
                cx.listener(move |this, _, window, cx| this.toggle(click.clone(), window, cx)),
            );
        let id = format!("use-for-popover-{id}");
        self.with_picker(open, id, trigger, PopoverPlacement::BelowStart, cx)
    }

    fn chips(&self, users: &[&Use], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut chips: Vec<AnyElement> = users.iter().map(|u| self.chip(u, cx)).collect();
        if !users.iter().any(|u| u.kind == UseKind::Default) {
            return chips;
        }
        let followers = self.setup.followers();
        if followers.len() <= FOLLOWERS || self.expanded {
            chips.extend(followers.into_iter().map(|u| self.chip(u, cx)));
        } else {
            let label = format!("{} more follow the default", followers.len());
            chips.push(
                Button::new("models-followers", label)
                    .style(ButtonStyle::Ghost)
                    .size(ControlSize::Small)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.expanded = true;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        chips
    }

    fn row(&self, model: &ModelRef, cx: &mut Context<Self>) -> PageItem {
        let ModelRef { provider, model_id } = model;
        let id = format!("{provider}-{model_id}");
        let name = self.name(model);
        let users = self.setup.users(model);
        let problem = self.problem(model);
        let mut chips = self.chips(&users, cx);
        if problem.is_none() {
            chips.push(self.use_for(model, &id, users.is_empty(), cx));
        }
        let item = PageItem::new(format!("model-{id}"), name.clone())
            .leading(Icon::new(provider_icon(provider, model_id)))
            .no_chevron()
            .when(!chips.is_empty(), |item| {
                item.below(h_flex().flex_wrap().gap_1().children(chips))
            });
        let item = match problem {
            Some(problem) => item.problem(problem),
            None => item.summary(provider_display_name(provider)),
        };
        let model = model.clone();
        if users.is_empty() {
            let remove = IconButton::new(
                SharedString::from(format!("remove-{id}")),
                IconName::X,
                format!("Remove {name}"),
            )
            .size(ControlSize::Small)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change_list(ListChange::Remove(model.clone()), cx)
            }));
            item.action(remove)
        } else {
            let replace = Button::new(SharedString::from(format!("replace-{id}")), "Replace")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .disabled(self.locked(cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_replace(model.clone(), None, window, cx)
                }));
            item.action(replace)
        }
    }

    pub(super) fn list(&self, rows: &[ModelRef], cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<PageItem> = rows.iter().map(|model| self.row(model, cx)).collect();
        v_flex()
            .w_full()
            .gap_2()
            .child(PageList::new("models-list", "Models").rows(rows))
            .when(self.setup.listed.is_empty(), |el| {
                el.child(
                    Label::new("The composer offers every model. Add models to offer only those.")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
            })
            .into_any_element()
    }
}
