use super::*;

fn target(page: &str, item: Option<&str>, section: Option<&str>) -> Location {
    resolve(&SettingsTarget {
        item: item.map(str::to_string),
        section: section.map(str::to_string),
        ..SettingsTarget::page(page)
    })
}

#[test]
fn every_nav_entry_has_a_page_and_every_page_a_nav_entry() {
    let ids: Vec<&str> = NAV
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    assert_eq!(ids.len(), PAGES.len());
    for id in ids {
        assert_eq!(get(id).id, id);
    }
}

#[test]
fn stale_or_foreign_page_ids_fall_back_to_general() {
    for old in ["agent-profiles", "profiles", "transcription", ""] {
        assert_eq!(target(old, None, None).page, DEFAULT_PAGE);
    }
}

#[test]
fn old_targets_land_where_their_content_lives_now() {
    let at = |page, item, section| {
        let l = target(page, item, section);
        (l.page, l.item)
    };
    assert_eq!(at("integrations", None, None), ("extensions", None));
    assert_eq!(
        at("providers", None, Some("custom-models")),
        ("providers", Some("custom-models".into()))
    );
    assert_eq!(at("providers", None, Some("api-keys")), ("providers", None));
    assert_eq!(at("general", Some("voice"), None), ("dictation", None));
    assert_eq!(at("titles", None, None), ("general", Some("titles".into())));
    assert_eq!(
        at("devices", None, Some("activity")),
        ("remote-access", Some("activity".into()))
    );
    assert_eq!(
        at("devices", None, None),
        ("remote-access", Some("devices".into()))
    );
}

#[test]
fn an_item_is_kept_only_on_pages_that_open_one() {
    assert_eq!(target("tools", Some("x"), None).item, None);
    assert_eq!(target("general", Some("nope"), None).item, None);
    assert_eq!(
        target("skills", Some("project:deploy"), None).item,
        Some("project:deploy".into())
    );
}
