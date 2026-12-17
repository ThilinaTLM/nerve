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
