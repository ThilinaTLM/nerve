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

#[gpui::test]
fn a_radio_row_stays_on_and_an_action_row_is_not_checked(cx: &mut gpui::TestAppContext) {
    cx.set_global(crate::Theme::new(crate::ThemeId::NerveDark));
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let window = cx.add_window(|window, cx| {
        let mut picker = Picker::new("options", PickerMode::Multi, window, cx);
        let rows = vec![
            PickerItem::new("newest", "Newest").radio().checked(true),
            PickerItem::new("reset", "Reset").action(),
        ];
        picker.set_sections(vec![PickerSection::new(None::<&str>, rows)], cx);
        picker
    });
    let picker = window.root(cx).unwrap();
    let seen = events.clone();
    let _events = cx.update(|cx| {
        cx.subscribe(&picker, move |_, event: &PickerEvent, _| {
            seen.borrow_mut().push(event.clone())
        })
    });
    picker.update(cx, |p, cx| {
        p.confirm(0, cx);
        p.confirm(1, cx);
        assert!(p.item(0, 0).checked && !p.item(0, 1).checked);
    });
    assert_eq!(
        *events.borrow(),
        vec![
            PickerEvent::Toggle {
                id: "newest".into(),
                checked: true
            },
            PickerEvent::Confirm("reset".into()),
        ]
    );
}

#[gpui::test]
fn prefiltered_rows_stay_whatever_is_typed(cx: &mut gpui::TestAppContext) {
    cx.set_global(crate::Theme::new(crate::ThemeId::NerveDark));
    let window = cx.add_window(|window, cx| {
        let mut picker = Picker::new("files", PickerMode::Single, window, cx)
            .prefiltered()
            .searchable("Search", window, cx);
        let rows = vec![PickerItem::new("src/app.rs", "app.rs")];
        picker.set_sections(vec![PickerSection::new(None::<&str>, rows)], cx);
        picker
    });
    let picker = window.root(cx).unwrap();
    let search = picker.read_with(cx, |p, _| p.search.clone().unwrap());
    search.update(cx, |field, cx| field.set_text("srpp", cx));
    cx.run_until_parked();
    picker.read_with(cx, |p, _| {
        assert_eq!(p.query, "srpp");
        assert_eq!(p.highlighted_id().map(|id| &**id), Some("src/app.rs"));
    });
}

#[test]
fn a_group_name_shows_its_whole_section() {
    let mut s = sections();
    s[0].group_names = &["agent browser"];
    let count = |query: &str| filter_entries(&s, false, query).len();
    // The header and both rows, from the start of any word of the name.
    assert_eq!(
        (count("agent b"), count("brow"), count("browser ")),
        (3, 3, 3)
    );
    // Not from inside a word, and rows still match by themselves.
    assert_eq!((count("rowser"), count("haiku")), (0, 2));
}
