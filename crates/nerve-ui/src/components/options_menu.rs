//! `OptionsMenu`: the header button of a side panel with the panel's view
//! options in a popover. Every panel's options look and work the same: groups
//! of rows with a check mark (on or off), a radio mark (one of the group) or
//! an icon (an action).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, Render, SharedString,
    Subscription, Window, prelude::FluentBuilder, rems,
};

use crate::components::{
    IconButton, Picker, PickerEvent, PickerMode, PickerSection, Popover, PopoverPlacement,
};
use crate::icon::IconName;
use crate::style::ControlSize;

type Sections = Rc<dyn Fn(&mut App) -> Vec<PickerSection>>;
type Choose = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type Status = Rc<dyn Fn(&mut App) -> (SharedString, bool)>;

pub struct OptionsMenu {
    id: &'static str,
    icon: IconName,
    name: SharedString,
    status: Option<Status>,
    sections: Sections,
    choose: Choose,
    open: bool,
    picker: Option<(Entity<Picker>, Subscription)>,
}

impl OptionsMenu {
    /// `sections` gives the current options, read when the menu opens and
    /// after each choice; `choose` applies the row with the given id. The
    /// menu stays open until [`Self::close`] or a click outside.
    pub fn new(
        id: &'static str,
        icon: IconName,
        name: impl Into<SharedString>,
        sections: impl Fn(&mut App) -> Vec<PickerSection> + 'static,
        choose: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id,
            icon,
            name: name.into(),
            status: None,
            sections: Rc::new(sections),
            choose: Rc::new(choose),
            open: false,
            picker: None,
        }
    }

    /// The button's name and whether it is highlighted, for options that
    /// hide something. Read on each render of the panel.
    pub fn status(mut self, status: impl Fn(&mut App) -> (SharedString, bool) + 'static) -> Self {
        self.status = Some(Rc::new(status));
        self
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.open) {
            cx.notify();
        }
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            return self.close(cx);
        }
        let id = self.id;
        let (picker, _) = self.picker.get_or_insert_with(|| {
            let picker = cx.new(|cx| {
                Picker::new(format!("{id}-picker"), PickerMode::Multi, window, cx)
                    .width(rems(16.))
                    .max_list_height(rems(20.))
            });
            let events =
                cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
                    PickerEvent::Toggle { id, .. } | PickerEvent::Confirm(id) => {
                        (this.choose.clone())(id, window, cx);
                        this.sync(cx);
                    }
                    PickerEvent::Dismiss => this.close(cx),
                    _ => {}
                });
            (picker, events)
        });
        let picker = picker.clone();
        self.open = true;
        self.sync(cx);
        picker.update(cx, |p, cx| p.reset(cx));
        window.focus(&picker.focus_handle(cx), cx);
        cx.notify();
    }

    fn sync(&self, cx: &mut Context<Self>) {
        let sections = (self.sections.clone())(cx);
        if let Some((picker, _)) = &self.picker {
            picker.update(cx, |p, cx| p.set_sections(sections, cx));
        }
    }
}

impl Render for OptionsMenu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        let (name, active) = match &self.status {
            Some(status) => (status.clone())(cx),
            None => (self.name.clone(), false),
        };
        let content = self.picker.as_ref().filter(|_| self.open);
        let this = cx.weak_entity();
        Popover::new(
            SharedString::from(format!("{}-popover", self.id)),
            IconButton::new(self.id, self.icon, name)
                .size(ControlSize::Medium)
                .selected(self.open || active)
                .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
        )
        .placement(PopoverPlacement::BelowEnd)
        .when_some(content, |p, (picker, _)| p.content(picker.clone()))
        .on_dismiss(move |_, cx| {
            let _ = this.update(cx, |this, cx| this.close(cx));
        })
    }
}
