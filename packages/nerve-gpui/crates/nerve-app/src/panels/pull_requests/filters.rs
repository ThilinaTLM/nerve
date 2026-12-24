//! The filter menu: drafts, labels, sort and reset.

use gpui::{AppContext as _, Context, Entity};
use nerve_ui::components::{OptionsMenu, PickerItem, PickerSection};
use nerve_ui::prelude::*;

use super::PullRequestsPanel;
use crate::github::filters::{Drafts, FilterConfig, Sort, available_labels};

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
fn sections(filters: &FilterConfig, labels: &[String]) -> Vec<PickerSection> {
    let mut sections = vec![PickerSection::new(
        Some("Drafts"),
        DRAFTS
            .iter()
            .map(|(value, id, label)| {
                PickerItem::new(format!("drafts:{id}"), *label)
                    .radio()
                    .checked(filters.drafts == *value)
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
                PickerItem::new(format!("sort:{id}"), *label)
                    .radio()
                    .checked(filters.sort == *value)
            })
            .collect(),
    ));
    if filters.active_count() > 0 {
        sections.push(PickerSection::new(
            None::<&str>,
            vec![
                PickerItem::new("reset", "Reset filters")
                    .icon(IconName::RotateCcw)
                    .action(),
            ],
        ));
    }
    sections
}

/// What choosing row `id` does to `filters`.
fn apply(filters: &FilterConfig, id: &str) -> FilterConfig {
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
    pub(super) fn filter_menu(cx: &mut Context<Self>) -> Entity<OptionsMenu> {
        let (panel, choose, status) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        cx.new(|_| {
            OptionsMenu::new(
                "pr-filters",
                IconName::ListFilter,
                "Filters and sorting",
                move |cx| {
                    let read = panel.update(cx, |this, cx| {
                        let labels = available_labels(&this.model.read(cx).overview().sources);
                        sections(&this.preferences(cx).filters, &labels)
                    });
                    read.unwrap_or_default()
                },
                move |id, _, cx| {
                    let _ = choose.update(cx, |this, cx| {
                        let mut prefs = this.preferences(cx);
                        prefs.filters = apply(&prefs.filters, id);
                        this.set_preferences(prefs, cx);
                    });
                },
            )
            .status(move |cx| {
                let active = status
                    .update(cx, |this, cx| this.preferences(cx).filters.active_count())
                    .unwrap_or(0);
                if active > 0 {
                    let name = format!("Pull request filters \u{b7} {active} active");
                    (name.into(), true)
                } else {
                    ("Filters and sorting".into(), false)
                }
            })
        })
    }
}
