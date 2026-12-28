use chrono::{Duration, Utc};

use super::*;

fn conv(id: &str, title: &str, extra: serde_json::Value) -> ConversationSummary {
    let mut base = serde_json::json!({
        "id": id, "projectId": "proj_1", "title": title, "status": "idle",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    });
    base.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(base).expect("summary")
}

fn ago(days: i64) -> String {
    (Utc::now() - Duration::days(days)).to_rfc3339()
}

fn reference(container: &str, n: &str, relationship: &str) -> serde_json::Value {
    serde_json::json!({
        "provider": "github", "kind": "pull_request", "container": container,
        "identifier": n, "relationship": relationship,
        "resourceKey": format!("github.com/{container}#{n}"),
        "url": format!("https://github.com/{container}/pull/{n}"),
    })
}

fn ids(section: &Section) -> Vec<&str> {
    section
        .rows
        .iter()
        .map(|r| r.conversation.id.as_str())
        .collect()
}

#[test]
fn sections_put_pinned_and_attention_first_then_days_with_done_last() {
    let today = Local::now().date_naive();
    let list = [
        conv(
            "old",
            "Old",
            serde_json::json!({"lastUserMessageAt": ago(30)}),
        ),
        conv(
            "today-done",
            "A",
            serde_json::json!({"lastUserMessageAt": ago(0), "completedAt": ago(0)}),
        ),
        conv(
            "today",
            "B",
            serde_json::json!({"lastUserMessageAt": ago(0)}),
        ),
        conv("failed", "C", serde_json::json!({"status": "failed"})),
        conv("waiting", "D", serde_json::json!({"status": "waiting"})),
        conv(
            "pinned",
            "E",
            serde_json::json!({"pinnedAt": ago(1), "status": "failed"}),
        ),
        conv(
            "week",
            "F",
            serde_json::json!({"lastUserMessageAt": ago(5)}),
        ),
    ];
    let s = sections(&list, today, false);
    let keys: Vec<_> = s.iter().map(|s| s.key).collect();
    assert_eq!(
        keys,
        [
            SectionKey::Pinned,
            SectionKey::NeedsYou,
            SectionKey::Today,
            SectionKey::Previous7Days,
            SectionKey::Older
        ]
    );
    assert_eq!(ids(&s[1]), ["waiting", "failed"]);
    assert_eq!(ids(&s[2]), ["today", "today-done"]);

    let hidden = sections(&list, today, true);
    assert_eq!(ids(&hidden[2]), ["today"]);
}

#[test]
fn recent_follows_the_last_prompt_and_ignores_pins() {
    let prompted = |days| serde_json::json!({ "lastUserMessageAt": ago(days) });
    let list = [
        conv(
            "pinned",
            "",
            serde_json::json!({ "lastUserMessageAt": ago(3), "pinnedAt": ago(0) }),
        ),
        conv("oldest", "", prompted(4)),
        conv("newest", "", prompted(1)),
        conv("second", "", prompted(2)),
    ];
    let ids: Vec<_> = recent(&list, 3).iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["newest", "second", "pinned"]);
}

#[test]
fn search_matches_titles_status_words_and_references() {
    let list = [
        conv("a", "Fix the login bug", serde_json::json!({})),
        conv("b", "Write docs", serde_json::json!({"status": "failed"})),
        conv(
            "c",
            "Review",
            serde_json::json!({"references": [reference("acme/web", "514", "created")]}),
        ),
    ];
    let hit = search(&list, "login", &Default::default());
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].conversation.id, "a");
    assert_eq!(hit[0].highlight, (8..13).collect::<Vec<_>>());

    assert_eq!(
        search(&list, "fai", &Default::default())[0].conversation.id,
        "b"
    );

    let by_number = search(&list, "#514", &Default::default());
    assert_eq!(by_number[0].conversation.id, "c");
    assert_eq!(
        by_number[0].matched_reference.as_deref(),
        Some("github.com/acme/web#514")
    );
    assert!(search(&list, "login zzz", &Default::default()).is_empty());
    // Letters in order across word starts.
    assert_eq!(
        search(&list, "fxlb", &Default::default())[0]
            .conversation
            .id,
        "a"
    );
}

#[test]
fn reference_slots_show_one_created_and_one_referenced() {
    let c = conv(
        "c",
        "T",
        serde_json::json!({"references": [
            reference("acme/web", "1", "referenced"),
            reference("acme/web", "2", "referenced"),
            reference("acme/web", "3", "created"),
        ]}),
    );
    let (shown, more) = reference_slots(&c.references, None);
    let n: Vec<_> = shown.iter().map(|r| r.identifier.as_str()).collect();
    assert_eq!((n, more), (vec!["3", "1"], 1));
    let (shown, _) = reference_slots(&c.references, Some("github.com/acme/web#2"));
    assert_eq!(shown[0].identifier, "2");
    let labels = repository_labels(&c.references);
    assert_eq!(
        reference_label(shown[0], &labels, Some("github.com/acme/web")),
        "#2"
    );
    assert_eq!(reference_label(shown[0], &labels, None), "web#2");
}

#[test]
fn repository_labels_add_the_owner_only_when_names_collide() {
    let c = conv(
        "c",
        "T",
        serde_json::json!({"references": [
            reference("acme/web", "1", "created"),
            reference("other/web", "2", "created"),
            reference("acme/api", "3", "created"),
        ]}),
    );
    let labels = repository_labels(&c.references);
    assert_eq!(labels["github.com/acme/web"], "acme/web");
    assert_eq!(labels["github.com/acme/api"], "api");
}

#[test]
fn remote_urls_become_repository_keys() {
    for url in [
        "git@github.com:Acme/Web.git",
        "https://github.com/acme/web",
        "https://token@github.com/acme/web.git/",
        "ssh://git@github.com:22/acme/web.git",
    ] {
        assert_eq!(
            remote_repository_key(url).as_deref(),
            Some("github.com/acme/web"),
            "{url}"
        );
    }
    assert_eq!(remote_repository_key("/srv/repos/web.git"), None);
    let config = "[core]\n\turl = nope\n[remote \"origin\"]\n\turl = git@github.com:acme/web.git\n";
    assert_eq!(
        origin_url(config).as_deref(),
        Some("git@github.com:acme/web.git")
    );
}

#[test]
fn prune_candidates_follow_the_strategy() {
    let list = [
        conv("new", "A", serde_json::json!({"updatedAt": ago(0)})),
        conv(
            "mid",
            "B",
            serde_json::json!({"updatedAt": ago(3), "completedAt": ago(3)}),
        ),
        conv("old", "C", serde_json::json!({"updatedAt": ago(40)})),
    ];
    assert_eq!(prune_candidates(&list, Prune::OlderThanDays(7)), ["old"]);
    assert_eq!(
        prune_candidates(&list, Prune::KeepLatest(1)),
        ["mid", "old"]
    );
    assert_eq!(prune_candidates(&list, Prune::Completed), ["mid"]);
}

#[test]
fn linked_conversations_put_creators_first_then_the_newest() {
    let at = |day: u32| format!("2026-01-0{day}T00:00:00.000Z");
    let with = |id: &str, day, refs: Vec<serde_json::Value>| {
        conv(
            id,
            id,
            serde_json::json!({"lastUserMessageAt": at(day), "references": refs}),
        )
    };
    let list = [
        with("other", 9, vec![reference("o/r", "8", "created")]),
        with("old", 1, vec![reference("o/r", "7", "referenced")]),
        with("new", 5, vec![reference("o/r", "7", "referenced")]),
        with("creator", 2, vec![reference("o/r", "7", "created")]),
    ];
    let ids: Vec<&str> = linked(&list, "github.com/o/r#7")
        .into_iter()
        .map(|(c, _)| c.id.as_str())
        .collect();
    assert_eq!(ids, ["creator", "new", "old"]);
}
