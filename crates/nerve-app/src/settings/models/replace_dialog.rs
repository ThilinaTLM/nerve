//! Replaces one model with another in every place at once.

use std::collections::HashSet;

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementId, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Toggled, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::components::{
    Checkbox, DialogShell, DialogSize, FormField, ModalLayer, ModalOptions, Picker, PickerEvent,
    PickerMode, Popover, PopoverPlacement,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::page::{ModelsPage, model_ref};
use super::setup::DEFAULT;
use crate::composer::settings::ModelRef;
use crate::views::model_picker::{model_of, model_sections};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    From,
    To,
}

struct ReplaceDialog {
    page: Entity<ModelsPage>,
    from: ModelRef,
    to: Option<ModelRef>,
    /// The uses the user took out, by key.
    skipped: HashSet<String>,
    skip_list: bool,
    open: Option<Side>,
    picker: Entity<Picker>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 2],
}

impl Focusable for ReplaceDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ModelsPage {
    pub(super) fn open_replace(
        &mut self,
        from: ModelRef,
        to: Option<ModelRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open = None;
        let page = cx.entity();
        let view = cx.new(|cx| ReplaceDialog::new(page, from, to, window, cx));
        ModalLayer::open(
            view,
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        cx.notify();
    }
}

impl ReplaceDialog {
    fn new(
        page: Entity<ModelsPage>,
        from: ModelRef,
        to: Option<ModelRef>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let picker = cx.new(|cx| {
            Picker::new("replace-model-picker", PickerMode::Single, window, cx)
                .searchable("Search models", window, cx)
                .width(rems(20.))
                .max_list_height(rems(16.))
                .empty_text("No models match.")
        });
        let subscriptions = [
            cx.observe(&page, |_, _, cx| cx.notify()),
            cx.subscribe(&picker, |this: &mut Self, _, event, cx| {
                match event {
                    PickerEvent::Confirm(id) => this.choose(id),
                    PickerEvent::Dismiss => this.open = None,
                    _ => {}
                }
                cx.notify();
            }),
        ];
        Self {
            page,
            from,
            to,
            skipped: HashSet::new(),
            skip_list: false,
            open: None,
            picker,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    fn choose(&mut self, id: &str) {
        let Some(model) = model_of(id) else { return };
        match self.open {
            Some(Side::From) => {
                if self.to.as_ref() == Some(&model) {
                    self.to = None;
                }
                self.from = model;
                self.skipped.clear();
                self.skip_list = false;
            }
            Some(Side::To) => self.to = Some(model),
            None => {}
        }
    }

    fn toggle(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == Some(side) {
            self.open = None;
            cx.notify();
            return;
        }
        let page = self.page.read(cx);
        // Only a model that is used or listed can be replaced.
        let models: Vec<&ModelInfo> = page
            .offered()
            .into_iter()
            .filter(|m| {
                let model = model_ref(m);
                match side {
                    Side::From => {
                        page.setup.listed.contains(&model) || !page.setup.users(&model).is_empty()
                    }
                    Side::To => model != self.from,
                }
            })
            .collect();
        let current = match side {
            Side::From => Some(&self.from),
            Side::To => self.to.as_ref(),
        };
        let sections = model_sections(&models, current, None);
        self.open = Some(side);
        self.picker.update(cx, |picker, cx| {
            picker.set_sections(sections, cx);
            picker.reset(cx);
            picker.focus(window, cx);
        });
        cx.notify();
    }

    fn field(&self, side: Side, cx: &mut Context<Self>) -> AnyElement {
        let (id, label, model) = match side {
            Side::From => ("replace-from", "Replace", Some(&self.from)),
            Side::To => ("replace-to", "With", self.to.as_ref()),
        };
        let page = self.page.read(cx);
        let text = model.map_or("Choose model".to_string(), |model| page.name(model));
        let icon =
            model.map(|m| Icon::new(provider_icon(&m.provider, &m.model_id)).size(IconSize::Small));
        let trigger = ButtonLike::new(id, format!("{label}: {text}"))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(self.open == Some(side))
            .on_click(cx.listener(move |this, _, window, cx| this.toggle(side, window, cx)))
            .children(icon)
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let this = cx.weak_entity();
        let popover = Popover::new(
            SharedString::from(format!("{id}-popover")),
            div().w_full().child(trigger),
        )
        .placement(PopoverPlacement::BelowStart)
        .when(self.open == Some(side), |p| p.content(self.picker.clone()))
        .on_dismiss(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.open = None;
                cx.notify();
            });
        });
        div()
            .flex_1()
            .min_w_0()
            .child(
                FormField::new(label)
                    .stacked()
                    .control(div().w_full().child(popover)),
            )
            .into_any_element()
    }

    fn place(
        &self,
        id: impl Into<ElementId>,
        label: String,
        note: String,
        checked: bool,
        toggle: impl Fn(&mut Self) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = cx.theme().colors.ghost.hover;
        h_flex()
            .id(id)
            .role(Role::CheckBox)
            .aria_label(SharedString::from(label.clone()))
            .aria_toggled(if checked {
                Toggled::True
            } else {
                Toggled::False
            })
            .tab_index(0)
            .px_3()
            .py_2()
            .gap_2()
            .cursor_pointer()
            .hover(|s| s.bg(hover))
            .focus_visible(|s| s.bg(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                toggle(this);
                cx.notify();
            }))
            .child(Checkbox::new(checked))
            .child(div().flex_1().min_w_0().child(Label::new(label).truncate()))
            .child(Label::new(note).color(TextColor::Muted))
            .into_any_element()
    }
}

impl Render for ReplaceDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let page = self.page.read(cx);
        let places: Vec<(String, String, String)> = page
            .setup
            .users(&self.from)
            .into_iter()
            .map(|used| {
                let level = page.level(used);
                let next = self.to.as_ref().map_or(level, |to| page.fitted(level, to));
                let note = if next == level {
                    level.label().to_string()
                } else {
                    format!("{} → {}", level.label(), next.label())
                };
                (used.key.clone(), used.label.clone(), note)
            })
            .collect();
        let listed = page.setup.listed.contains(&self.from);
        let list = listed && !self.skip_list;
        let chosen: Vec<String> = places
            .iter()
            .map(|(key, ..)| key.clone())
            .filter(|key| !self.skipped.contains(key))
            .collect();
        let count = chosen.len() + usize::from(list);
        let mut rows: Vec<AnyElement> = places
            .into_iter()
            .map(|(key, label, note)| {
                let checked = !self.skipped.contains(&key);
                let id = SharedString::from(format!("replace-in-{key}"));
                let toggle = move |this: &mut Self| {
                    if !this.skipped.remove(&key) {
                        this.skipped.insert(key.clone());
                    }
                };
                self.place(id, label, note, checked, toggle, cx)
            })
            .collect();
        if listed {
            let toggle = |this: &mut Self| this.skip_list = !this.skip_list;
            rows.push(self.place(
                "replace-in-list",
                "Model list".into(),
                String::new(),
                list,
                toggle,
                cx,
            ));
        }
        // A conversation without a model of its own resolves the default anew.
        let about = if chosen.iter().any(|key| key == DEFAULT) {
            "Open conversations that use the default model switch too. Sub-agents already \
             started keep their model."
        } else {
            "Sub-agents already started keep their model."
        };
        let border = cx.theme().colors.border.default;
        let submit = match count {
            1 => "Replace in 1 place".to_string(),
            n => format!("Replace in {n} places"),
        };
        let fields = h_flex()
            .gap_3()
            .child(self.field(Side::From, cx))
            .child(self.field(Side::To, cx));
        let (page, from, to) = (self.page.clone(), self.from.clone(), self.to.clone());
        DialogShell::new("replace-model", &self.focus, "Replace a model")
            .description(about)
            .size(DialogSize::Small)
            .child(fields)
            .child(
                v_flex()
                    .w_full()
                    .rounded(radius::LG)
                    .border_1()
                    .border_color(border)
                    .overflow_hidden()
                    .children(rows),
            )
            .footer(
                Button::new("replace-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("replace-confirm", submit)
                    .style(ButtonStyle::Solid)
                    .disabled(self.to.is_none() || count == 0)
                    .on_click(move |_, window, cx| {
                        if let Some(to) = to.clone() {
                            let from = from.clone();
                            page.update(cx, |page, cx| page.replace(from, to, &chosen, list, cx));
                        }
                        ModalLayer::close(window, cx);
                    }),
            )
    }
}
