//! The filter menu: drafts, labels, sort and reset, in a popover picker.

use gpui::{
    AppContext as _, Context, Entity, Focusable as _, SharedString, Subscription, Window, rems,
};
use nerve_ui::components::{
    IconButton, Picker, PickerEvent, PickerItem, PickerMode, PickerSection, Popover,
    PopoverPlacement,
};
use nerve_ui::prelude::*;

use super::PullRequestsPanel;
use crate::github::filters::{Drafts, FilterConfig, Sort, available_labels};
use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, IntoElement};

#[derive(Default)]
pub(super) struct FilterMenu {
    open: bool,
    picker: Option<Entity<Picker>>,
    _subscription: Option<Subscription>,
}

const DRAFTS: [(Drafts, &str, &str); 3] = [
    (Drafts::Include, "include", "Include drafts"),
    (Drafts::Exclude, "exclude", "Exclude drafts"),
    (Drafts::Only, "only", "Only drafts"),
];
const SORTS: [(Sort, &str, &str); 2] = [
    (Sort::UpdatedDesc, "updated-desc", "Recently updated"),
    (Sort::UpdatedAsc, "updated-asc", "Least recently updated"),
];

/// The picker's sections for the current filters and the labels on offer.
pub(super) fn sections(filters: &FilterConfig, labels: &[String]) -> Vec<PickerSection> {
    let mut sections = vec![PickerSection::new(
        Some("Drafts"),
        DRAFTS
            .iter()
            .map(|(value, id, label)| {
                PickerItem::new(format!("drafts:{id}"), *label).checked(filters.drafts == *value)
            })
            .collect(),
    )];
    // Selected labels stay listed even after their last PR disappears.
    let mut all: Vec<String> = labels.to_vec();
    for label in &filters.labels {
        if !all.iter().any(|l| l.eq_ignore_ascii_case(label)) {
            all.push(label.clone());
        }
    }
    all.sort_by_key(|l| l.to_lowercase());
    if !all.is_empty() {
        sections.push(PickerSection::new(
            Some("Labels"),
            all.iter()
                .map(|label| {
                    PickerItem::new(format!("label:{label}"), label.clone())
                        .checked(filters.labels.iter().any(|l| l == label))
                })
                .collect(),
        ));
    }
    sections.push(PickerSection::new(
        Some("Sort"),
        SORTS
            .iter()
            .map(|(value, id, label)| {
                PickerItem::new(format!("sort:{id}"), *label).checked(filters.sort == *value)
            })
            .collect(),
    ));
    if filters.active_count() > 0 {
        sections.push(PickerSection::new(
            None::<&str>,
            vec![PickerItem::new("reset", "Reset filters").icon(IconName::RotateCcw)],
        ));
    }
    sections
}

/// What choosing row `id` does to `filters`.
pub(super) fn apply(filters: &FilterConfig, id: &str) -> FilterConfig {
    let mut next = filters.clone();
    if id == "reset" {
        return FilterConfig::default();
    }
    if let Some(value) = id.strip_prefix("drafts:") {
        if let Some((drafts, _, _)) = DRAFTS.iter().find(|(_, key, _)| *key == value) {
            next.drafts = *drafts;
        }
    } else if let Some(value) = id.strip_prefix("sort:") {
        if let Some((sort, _, _)) = SORTS.iter().find(|(_, key, _)| *key == value) {
            next.sort = *sort;
        }
    } else if let Some(label) = id.strip_prefix("label:") {
        if next.labels.iter().any(|l| l == label) {
            next.labels.retain(|l| l != label);
        } else {
            next.labels.push(label.to_string());
        }
    }
    next
}

impl PullRequestsPanel {
    pub(super) fn filter_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let prefs = self.preferences(cx);
        let active = prefs.filters.active_count();
        let open = self.filters.open;
        let picker = self.filters.picker.clone();
        let dismiss = cx.entity().downgrade();
        let name = if active > 0 {
            format!("Pull request filters \u{b7} {active} active")
        } else {
            "Filters and sorting".to_string()
        };
        Popover::new(
            "pr-filters-popover",
            IconButton::new("pr-filters", IconName::ListFilter, SharedString::from(name))
                .size(ControlSize::Medium)
                .selected(open || active > 0)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_filters(window, cx))),
        )
        .placement(PopoverPlacement::BelowEnd)
        .when(open, |p| p.when_some(picker, |p, picker| p.content(picker)))
        .on_dismiss(move |_, cx| {
            let _ = dismiss.update(cx, |this, cx| {
                this.filters.open = false;
                cx.notify();
            });
        })
        .into_any_element()
    }

    fn toggle_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.filters.open {
            self.filters.open = false;
            cx.notify();
            return;
        }
        let picker = match self.filters.picker.clone() {
            Some(picker) => picker,
            None => {
                let picker = cx.new(|cx| {
                    Picker::new("pr-filter-picker", PickerMode::Multi, window, cx)
                        .width(rems(16.))
                        .max_list_height(rems(20.))
                });
                self.filters._subscription = Some(cx.subscribe_in(
                    &picker,
                    window,
                    |this, _, event: &PickerEvent, _window, cx| match event {
                        PickerEvent::Toggle { id, .. } | PickerEvent::Confirm(id) => {
                            let mut prefs = this.preferences(cx);
                            prefs.filters = apply(&prefs.filters, id);
                            this.set_preferences(prefs, cx);
                            this.sync_filter_picker(cx);
                        }
                        PickerEvent::Dismiss => {
                            this.filters.open = false;
                            cx.notify();
                        }
                        _ => {}
                    },
                ));
                self.filters.picker = Some(picker.clone());
                picker
            }
        };
        self.filters.open = true;
        self.sync_filter_picker(cx);
        picker.update(cx, |p, cx| p.reset(cx));
        window.focus(&picker.focus_handle(cx), cx);
        cx.notify();
    }

    fn sync_filter_picker(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.filters.picker.clone() else {
            return;
        };
        let prefs = self.preferences(cx);
        let labels = {
            let model = self.model.read(cx);
            available_labels(&model.overview().sources)
        };
        picker.update(cx, |p, cx| {
            p.set_sections(sections(&prefs.filters, &labels), cx)
        });
    }
}
