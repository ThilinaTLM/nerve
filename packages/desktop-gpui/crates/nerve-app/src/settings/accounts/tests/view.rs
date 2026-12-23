use chrono::{DateTime, Utc};
use serde_json::json;

use super::*;

fn kind(name: &str, platform: Option<&str>) -> AccountKind {
    AccountKind {
        kind: name.into(),
        label: format!("{name} account"),
        platform: platform.map(str::to_string),
        ..AccountKind::default()
    }
}

fn row(kind_name: &str, id: &str, name: &str, level: &str, state: &str) -> Row {
    Row {
        account: Account {
            kind: kind_name.into(),
            id: id.into(),
            name: name.into(),
            level: level.into(),
            project_id: (level == "project").then(|| "one".into()),
            state: state.into(),
            ..Account::default()
        },
        kind: Some(kind(kind_name, None)),
        owner: Some(Owner {
            id: format!("{kind_name}-ext"),
            name: if kind_name == "tavily" { "Web" } else { "Jira" }.into(),
            project_only: kind_name == "jira",
        }),
    }
}

fn ids(rows: Vec<&Row>) -> Vec<&str> {
    rows.iter().map(|r| r.account.id.as_str()).collect()
}

#[test]
fn search_covers_name_kind_extension_level_and_state() {
    let rows = [
        row("tavily", "1", "Work", "user", "ready"),
        row("tavily", "2", "Home", "user", "needs_sign_in"),
        row("jira", "3", "Team", "project", "ready"),
    ];
    let found = |query| ids(search(&rows, query, Some("Acme")));
    assert_eq!(found(""), ["1", "2", "3"]);
    assert_eq!(found("WORK"), ["1"]);
    assert_eq!(found("web"), ["1", "2"]);
    assert_eq!(found("web needs sign-in"), ["2"]);
    assert_eq!(found("project"), ["3"]);
    assert_eq!(found("acme jira"), ["3"]);
    assert!(found("user failed").is_empty());
}

#[test]
fn a_platform_finds_the_accounts_of_every_extension() {
    let mut a = row("gh-a", "1", "A", "user", "ready");
    let mut b = row("gh-b", "2", "B", "user", "ready");
    a.kind = Some(kind("gh-a", Some("github")));
    b.kind = Some(kind("gh-b", Some("github")));
    let rows = [a, b, row("jira", "3", "C", "user", "ready")];
    assert_eq!(ids(search(&rows, "github", None)), ["1", "2"]);
}

#[test]
fn a_level_allows_its_moves() {
    let user = row("tavily", "a", "A", "user", "ready");
    let project = row("tavily", "a", "A", "project", "ready");
    let pinned = row("jira", "a", "A", "project", "ready");
    let choices = |move_to, duplicate: &[&'static str]| LevelChoices {
        move_to,
        duplicate: duplicate.to_vec(),
    };
    assert_eq!(
        level_choices(&user, true),
        choices(Some("project"), &["user", "project"])
    );
    assert_eq!(level_choices(&user, false), choices(None, &["user"]));
    assert_eq!(
        level_choices(&project, true),
        choices(Some("user"), &["user", "project"])
    );
    // A kind a project extension defines stays in its project.
    assert_eq!(level_choices(&pinned, true), choices(None, &["project"]));
}

#[test]
fn only_a_signed_in_account_warns_before_a_copy() {
    let ready = row("tavily", "a", "A", "user", "ready");
    let waiting = row("tavily", "a", "A", "user", "needs_sign_in");
    assert!(
        duplicate_warning(&ready, true)
            .unwrap()
            .contains("signs the other out")
    );
    assert_eq!(duplicate_warning(&ready, false), None);
    assert_eq!(duplicate_warning(&waiting, true), None);
}

#[test]
fn problems_and_summaries_say_why() {
    let mut account = row("tavily", "a", "A", "user", "unavailable").account;
    account.error = Some("Defined by the A extension.".into());
    assert_eq!(
        problem(&account).as_deref(),
        Some("Defined by the A extension.")
    );
    account.state = "needs_sign_in".into();
    account.error = None;
    assert_eq!(problem(&account).as_deref(), Some("Needs credentials"));

    let mut with_site = row("jira", "a", "A", "user", "ready");
    let fields = &mut with_site.kind.as_mut().unwrap().fields;
    fields.insert("name".into(), json!({}));
    fields.insert("site".into(), json!({}));
    with_site
        .account
        .fields
        .insert("site".into(), json!("https://x.test"));
    assert_eq!(summary(&with_site).as_deref(), Some("https://x.test"));
}

#[test]
fn a_health_result_reads_as_one_line() {
    let now: DateTime<Utc> = "2026-01-01T02:00:00Z".parse().unwrap();
    let health = |status: &str, message: &str, at: &str| Health {
        status: status.into(),
        message: Some(message.into()),
        checked_at: at.into(),
        ..Health::default()
    };
    assert_eq!(
        health_summary(
            &health("restricted", "No access.\nMore", "2026-01-01T01:55:00Z"),
            now
        ),
        "Access restricted · No access. · checked 5 min ago"
    );
    assert_eq!(
        health_summary(&health("verified", "ok", "2026-01-01T00:00:00Z"), now),
        "Verified · checked 2 h ago"
    );
    let long = health("rejected", &"a".repeat(120), "2026-01-01T02:00:00Z");
    assert!(health_summary(&long, now).contains(&format!("{}…", "a".repeat(89))));
    assert!(unhealthy(Some("unreachable")));
    assert!(!unhealthy(Some("verified")));
    assert!(!unhealthy(None));
}

#[test]
fn only_the_open_projects_accounts_are_listed_with_the_users() {
    let account = |id: &str, project: Option<&str>| Account {
        id: id.into(),
        level: if project.is_some() { "project" } else { "user" }.into(),
        project_id: project.map(str::to_string),
        ..Account::default()
    };
    let data = Accounts {
        accounts: vec![
            account("u", None),
            account("p1", Some("one")),
            account("p2", Some("two")),
        ],
        kinds: Vec::new(),
    };
    let listed = |project| {
        visible_rows(&data, project, &Default::default())
            .into_iter()
            .map(|r| r.account.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(Some("one")), ["u", "p1"]);
    assert_eq!(listed(None), ["u"]);
}
