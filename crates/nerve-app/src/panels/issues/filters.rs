//! The filter menu: labels, sort and reset.

use gpui::{AppContext as _, Context, Entity};
use nerve_ui::components::{OptionsMenu, PickerItem, PickerSection};
use nerve_ui::prelude::*;

use super::IssuesPanel;
use crate::github::filters::Sort;
use crate::github::issues::filters::Preferences;

const SORTS: [(Sort, &str, &str); 2] = [
    (Sort::UpdatedDesc, "updated-desc", "Recently updated"),
    (Sort::UpdatedAsc, "updated-asc", "Least recently updated"),
];

/// The picker's sections for the current filters and the labels on offer.
fn sections(preferences: &Preferences, labels: &[String]) -> Vec<PickerSection> {
    let chosen = |label: &str| {
        let mut labels = preferences.labels.iter();
        labels.any(|l| l.eq_ignore_ascii_case(label))
    };
    // A chosen label stays listed after its last issue is gone.
    let gone = preferences
        .labels
        .iter()
        .filter(|label| !labels.iter().any(|l| l.eq_ignore_ascii_case(label)));
    let labels: Vec<PickerItem> = labels
        .iter()
        .chain(gone)
        .map(|label| {
            PickerItem::new(format!("label:{label}"), label.clone()).checked(chosen(label))
        })
        .collect();
    let mut sections = Vec::new();
    if !labels.is_empty() {
        sections.push(PickerSection::new(Some("Labels"), labels));
    }
    sections.push(PickerSection::new(
        Some("Sort"),
        SORTS
            .iter()
            .map(|(value, id, label)| {
                PickerItem::new(format!("sort:{id}"), *label)
                    .radio()
                    .checked(preferences.sort == *value)
            })
            .collect(),
    ));
    if preferences.active_count() > 0 {
        let reset = PickerItem::new("reset", "Reset filters")
            .icon(IconName::RotateCcw)
            .action();
        sections.push(PickerSection::new(None::<&str>, vec![reset]));
    }
    sections
}

/// What choosing row `id` does.
fn apply(preferences: &mut Preferences, id: &str) {
    if id == "reset" {
        *preferences = Preferences {
            quick: preferences.quick,
            ..Preferences::default()
        };
    } else if let Some(value) = id.strip_prefix("sort:") {
        if let Some((sort, ..)) = SORTS.iter().find(|(_, key, _)| *key == value) {
            preferences.sort = *sort;
        }
    } else if let Some(label) = id.strip_prefix("label:") {
        let before = preferences.labels.len();
        preferences
            .labels
            .retain(|l| !l.eq_ignore_ascii_case(label));
        if preferences.labels.len() == before {
            preferences.labels.push(label.to_string());
        }
    }
}

impl IssuesPanel {
    pub(super) fn filter_menu(cx: &mut Context<Self>) -> Entity<OptionsMenu> {
        let (panel, choose, status) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        cx.new(|_| {
            OptionsMenu::new(
                "issue-filters",
                IconName::ListFilter,
                "Filters and sorting",
                move |cx| {
                    let read = panel.update(cx, |this, _| {
                        sections(&this.preferences, &this.overview.labels)
                    });
                    read.unwrap_or_default()
                },
                move |id, _, cx| {
                    let _ = choose.update(cx, |this, cx| {
                        this.change(cx, |preferences| apply(preferences, id));
                    });
                },
            )
            .status(move |cx| {
                let active = status
                    .update(cx, |this, _| this.preferences.active_count())
                    .unwrap_or(0);
                if active > 0 {
                    let name = format!("Issue filters \u{b7} {active} active");
                    (name.into(), true)
                } else {
                    ("Filters and sorting".into(), false)
                }
            })
        })
    }
}
