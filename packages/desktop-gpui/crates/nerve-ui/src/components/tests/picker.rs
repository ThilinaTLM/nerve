use super::*;

fn sections() -> Vec<PickerSection> {
    vec![
        PickerSection::new(
            Some("Anthropic"),
            vec![
                PickerItem::new("opus", "Claude Opus").secondary("anthropic"),
                PickerItem::new("haiku", "Claude Haiku").disabled(Some("No key")),
            ],
        ),
        PickerSection::new(
            None::<SharedString>,
            vec![PickerItem::new("gpt", "GPT").secondary("OpenAI")],
        ),
    ]
}

#[test]
fn filters_on_label_and_secondary_and_drops_empty_groups() {
    let s = sections();
    assert_eq!(
        filter_entries(&s, true, ""),
        vec![
            Entry::Switch,
            Entry::Header(0),
            Entry::Item {
                section: 0,
                item: 0
            },
            Entry::Item {
                section: 0,
                item: 1
            },
            Entry::Item {
                section: 1,
                item: 0
            },
        ]
    );
    assert_eq!(
        filter_entries(&s, true, "openai"),
        vec![Entry::Item {
            section: 1,
            item: 0
        }]
    );
    assert_eq!(
        filter_entries(&s, false, "haiku"),
        vec![
            Entry::Header(0),
            Entry::Item {
                section: 0,
                item: 1
            }
        ]
    );
}

#[test]
fn step_skips_unselectable_and_wraps() {
    let selectable = [false, true, false, true];
    assert_eq!(step(&selectable, None, true), Some(1));
    assert_eq!(step(&selectable, Some(1), true), Some(3));
    assert_eq!(step(&selectable, Some(3), true), Some(1));
    assert_eq!(step(&selectable, Some(1), false), Some(3));
    assert_eq!(step(&[false, false], None, true), None);
    assert_eq!(step(&[], Some(0), true), None);
}

#[test]
fn scroll_target_brings_the_group_header_along() {
    let entries = filter_entries(&sections(), false, "");
    // [Header, Item, Item, Item]: the first item of a group shows its header.
    assert_eq!(scroll_target(&entries, 1), 0);
    assert_eq!(scroll_target(&entries, 2), 2);
    assert_eq!(scroll_target(&entries, 3), 3);
    assert_eq!(scroll_target(&entries, 0), 0);
}

#[test]
fn virtual_list_height_is_rows_capped() {
    assert_eq!(virtual_list_height(0, 2., 10.), 0.);
    assert_eq!(virtual_list_height(3, 2., 10.), 6.);
    assert_eq!(virtual_list_height(100, 2., 10.), 10.);
}
