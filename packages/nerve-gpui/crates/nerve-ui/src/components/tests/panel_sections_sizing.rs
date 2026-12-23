use super::*;

const HEADER: f32 = 32.;
const MIN_CHANGES: f32 = 96.;

fn list() -> SectionSizing {
    SectionSizing {
        collapsible: false,
        fit_content: true,
        auto_max_share: 0.5,
        ..SectionSizing::new("list", 56.)
    }
}
fn branch() -> SectionSizing {
    SectionSizing {
        header_px: HEADER,
        auto_max_share: 0.45,
        ..SectionSizing::new("branch", HEADER + 32.)
    }
}
fn changes() -> SectionSizing {
    SectionSizing {
        header_px: HEADER,
        ..SectionSizing::new("changes", MIN_CHANGES)
    }
}

fn all() -> Vec<SectionSizing> {
    vec![list(), branch(), changes()]
}
fn collapsed(ids: &[&str]) -> SectionsLayout {
    SectionsLayout {
        collapsed: ids.iter().map(|id| (id.to_string(), true)).collect(),
        sizes: BTreeMap::new(),
    }
}
fn sized(sizes: &[(&str, f32)]) -> SectionsLayout {
    SectionsLayout {
        collapsed: BTreeMap::new(),
        sizes: sizes.iter().map(|(id, s)| (id.to_string(), *s)).collect(),
    }
}
fn heights(areas: &[SectionSizing], layout: &SectionsLayout, total: f32) -> Vec<f32> {
    section_heights(areas, layout, total, &[200., 120., 0.])
}
fn sum(v: &[f32]) -> f32 {
    v.iter().sum()
}

#[test]
fn automatic_sections_fit_content_and_the_last_takes_the_rest() {
    let open = SectionsLayout::default();
    assert_eq!(heights(&all(), &open, 1000.), [200., 120., 680.]);
}

#[test]
fn automatic_is_capped_and_manual_sizes_are_exact() {
    let open = SectionsLayout::default();
    let big = |l: &SectionsLayout, content: [f32; 3]| section_heights(&all(), l, 1000., &content);
    assert_eq!(big(&open, [900., 120., 0.])[0], 500.);
    assert_eq!(big(&sized(&[("list", 0.3)]), [900., 120., 0.])[0], 300.);
    assert_eq!(big(&sized(&[("list", 0.4)]), [200., 120., 0.])[0], 400.);
    assert_eq!(big(&sized(&[("branch", 0.3)]), [200., 120., 0.])[1], 300.);
    assert_eq!(big(&sized(&[("branch", 0.2)]), [200., 800., 0.])[1], 200.);
}

#[test]
fn collapsed_sections_are_their_header_and_the_lowest_open_fills() {
    assert_eq!(
        heights(&all(), &collapsed(&["changes"]), 1000.),
        [200., 1000. - 200. - HEADER, HEADER]
    );
    assert_eq!(
        heights(&all(), &collapsed(&["branch", "changes"]), 1000.),
        [1000. - 2. * HEADER, HEADER, HEADER]
    );
    assert_eq!(
        heights(&[branch(), changes()], &collapsed(&["changes"]), 1000.),
        [1000. - HEADER, HEADER]
    );
    let mut layout = collapsed(&["changes"]);
    layout.sizes.insert("branch".into(), 0.2);
    assert_eq!(sum(&heights(&all(), &layout, 1000.)), 1000.);
}

#[test]
fn default_collapsed_applies_until_the_layout_says_otherwise() {
    let mut s = changes();
    s.default_collapsed = true;
    assert!(!is_open(&s, &SectionsLayout::default()));
    assert!(is_open(
        &s,
        &SectionsLayout::default().with_collapsed("changes", false)
    ));
}

#[test]
fn a_higher_fill_priority_wins_over_position() {
    let mut top = list();
    top.fill = Some(10);
    let areas = [top, branch(), changes()];
    assert_eq!(
        heights(&areas, &SectionsLayout::default(), 1000.),
        [784., 120., 96.]
    );
}

#[test]
fn heights_fill_the_panel_whenever_a_section_is_open() {
    for branch_off in [true, false] {
        for changes_off in [true, false] {
            for with_list in [true, false] {
                if !with_list && branch_off && changes_off {
                    continue;
                }
                let mut ids = vec![];
                if branch_off {
                    ids.push("branch");
                }
                if changes_off {
                    ids.push("changes");
                }
                let areas = if with_list {
                    all()
                } else {
                    vec![branch(), changes()]
                };
                assert_eq!(sum(&heights(&areas, &collapsed(&ids), 1000.)), 1000.);
            }
        }
    }
}

#[test]
fn the_filling_section_keeps_its_minimum_upper_sections_give_first() {
    let layout = sized(&[("list", 0.9), ("branch", 0.9)]);
    let result = heights(&all(), &layout, 400.);
    assert_eq!(result[2], MIN_CHANGES);
    assert_eq!(sum(&result), 400.);
}

#[test]
fn heights_never_exceed_the_total() {
    for total in [0., 40., 90., 150.] {
        let result = heights(&all(), &SectionsLayout::default(), total);
        assert!((sum(&result) - total).abs() < 1e-3);
        assert!(result.iter().all(|h| *h >= 0.));
    }
}

#[test]
fn dividers_resize_an_open_section_above_never_the_filling_one() {
    let open = SectionsLayout::default();
    let drag = |i, l: &SectionsLayout, a: &[SectionSizing]| is_divider_draggable(a, l, i);
    assert!(drag(0, &open, &all()));
    assert!(!drag(0, &collapsed(&["branch", "changes"]), &all()));
    assert!(drag(1, &open, &all()));
    assert!(!drag(1, &collapsed(&["branch"]), &all()));
    assert!(!drag(1, &collapsed(&["changes"]), &all()));
    assert!(drag(0, &open, &[branch(), changes()]));
    assert_eq!(size_for(250., 1000.), Some(0.25));
    assert_eq!(size_for(10., 1000.), Some(0.05));
    assert_eq!(size_for(10., 0.), None);
}

#[test]
fn layout_updates_are_immutable_and_plain_data() {
    let open = SectionsLayout::default();
    let next = open
        .with_collapsed("branch", true)
        .with_size("list", Some(0.3));
    assert_eq!(
        next,
        SectionsLayout {
            collapsed: [("branch".to_string(), true)].into(),
            sizes: [("list".to_string(), 0.3)].into(),
        }
    );
    assert_eq!(open, SectionsLayout::default());
    assert!(next.with_size("list", None).sizes.is_empty());
    let json = serde_json::to_string(&next).unwrap();
    assert_eq!(serde_json::from_str::<SectionsLayout>(&json).unwrap(), next);
    assert_eq!(serde_json::from_str::<SectionsLayout>("{}").unwrap(), open);
}
