use nerve_contracts::PromptSuggestionStatus;
use serde_json::{Value, json};

use super::{Context, file, setup};

async fn first_builtin(context: &Context, project: Option<&str>) -> Value {
    let listed = context.suggestions.list_statuses(project).await;
    let listed: Vec<PromptSuggestionStatus> = listed.expect("statuses");
    listed
        .iter()
        .map(|status| json!(status))
        .find(|status| status["sourceKind"] == "builtin")
        .expect("a built-in")
}

async fn update(context: &Context, key: &str, enabled: Option<bool>, project: bool) {
    let mut request = json!({ "definitionKey": key, "enabled": enabled });
    if project {
        request["scope"] = "project".into();
        request["projectId"] = "proj_a".into();
    }
    let request = serde_json::from_value(request).expect("request");
    let updated = context.suggestions.update_enabled(request).await;
    updated.expect("updated");
}

async fn project_file(context: &Context) -> Value {
    let found = context.suggestions.project_file("proj_a").await;
    json!(found.expect("file"))
}

async fn decide(context: &Context, digest: &str, trusted: bool) -> bool {
    let decided = context
        .suggestions
        .decide_project_file("proj_a", digest, trusted)
        .await;
    decided.expect("decided")
}

fn state(status: &Value) -> (Value, Value, Value) {
    (
        status["enabled"].clone(),
        status["userEnabled"].clone(),
        status["projectEnabled"].clone(),
    )
}

#[tokio::test]
async fn enablement_is_the_projects_else_the_users_else_the_default() {
    let context = setup().await;
    let base = first_builtin(&context, Some("proj_a")).await;
    let key = base["definitionKey"].as_str().expect("key").to_owned();
    let default = base["defaultEnabled"].as_bool().expect("default");
    let none = Value::Null;
    assert_eq!(state(&base), (json!(default), none.clone(), none.clone()));

    update(&context, &key, Some(!default), false).await;
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(
        state(&status),
        (json!(!default), json!(!default), none.clone())
    );

    update(&context, &key, Some(default), true).await;
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(
        state(&status),
        (json!(default), json!(!default), json!(default))
    );
    let user_only = first_builtin(&context, None).await;
    assert_eq!(user_only["enabled"], json!(!default));

    update(&context, &key, None, true).await;
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(
        state(&status),
        (json!(!default), json!(!default), none.clone())
    );
    update(&context, &key, None, false).await;
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(status["enabled"], json!(default));
}

#[tokio::test]
async fn a_project_file_counts_only_with_its_exact_bytes_trusted() {
    let context = setup().await;
    let base = first_builtin(&context, Some("proj_a")).await;
    let key = base["definitionKey"].as_str().expect("key").to_owned();
    let default = base["defaultEnabled"].as_bool().expect("default");
    let path = context
        .dir
        .path()
        .join("work/.nerve/config/prompt-suggestions.json");
    let write = |enabled: bool| {
        let body = json!({ "version": 1, "enabled": { key.as_str(): enabled } });
        file(path.clone(), &body.to_string());
    };
    write(!default);
    let found = project_file(&context).await;
    assert_eq!(found["status"], "needs_review");
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(state(&status).0, json!(default));

    assert!(!decide(&context, &"0".repeat(64), true).await);
    let digest = found["digest"].as_str().expect("digest");
    assert!(decide(&context, digest, true).await);
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(status["projectEnabled"], json!(!default));

    write(default);
    let found = project_file(&context).await;
    assert_eq!(found["status"], "needs_review");
    let digest = found["digest"].as_str().expect("digest");
    decide(&context, digest, false).await;
    assert_eq!(project_file(&context).await["status"], "declined");
}

#[tokio::test]
async fn edits_in_the_app_keep_trust_and_never_grant_it() {
    let context = setup().await;
    let base = first_builtin(&context, Some("proj_a")).await;
    let key = base["definitionKey"].as_str().expect("key").to_owned();
    update(&context, &key, Some(true), true).await;
    assert_eq!(project_file(&context).await["status"], "trusted");
    update(&context, &key, Some(false), true).await;
    assert_eq!(project_file(&context).await["status"], "trusted");

    let path = context
        .dir
        .path()
        .join("work/.nerve/config/prompt-suggestions.json");
    file(path, r#"{ "version": 1, "enabled": { "other": true } }"#);
    update(&context, &key, Some(true), true).await;
    let found = project_file(&context).await;
    assert_eq!(found["status"], "needs_review");
    let status = first_builtin(&context, Some("proj_a")).await;
    assert_eq!(status["projectEnabled"], Value::Null);

    let digest = found["digest"].as_str().expect("digest");
    decide(&context, digest, false).await;
    update(&context, &key, Some(false), true).await;
    assert_eq!(project_file(&context).await["status"], "declined");
}

#[tokio::test]
async fn suggestion_files_load_one_by_one() {
    let context = setup().await;
    let folder = context.dir.path().join("work/.nerve/suggestions");
    let newer = "---\nschemaVersion: 3\nname: newer\n---\n\nNewer suggestion.\n";
    for (name, text) in [
        (
            "healthy",
            "---\nschemaVersion: 2\nname: healthy\n---\n\nA healthy suggestion.\n",
        ),
        (
            "older",
            "---\nschemaVersion: 1\nname: older\nenable:\n  js: 'true'\n---\n\nOlder.\n",
        ),
        (
            "unversioned",
            "---\nname: unversioned\n---\n\nOld suggestion.\n",
        ),
        ("invalid", "---\nschemaVersion: 2\nname: invalid\n---\n\n"),
        ("newer", newer),
    ] {
        file(folder.join(format!("{name}.md")), text);
    }
    let listed = context.suggestions.list_statuses(Some("proj_a")).await;
    let mut names: Vec<String> = listed
        .expect("statuses")
        .iter()
        .map(|status| json!(status))
        .filter(|status| status["sourceKind"] == "project")
        .filter_map(|status| status["name"].as_str().map(str::to_owned))
        .collect();
    names.sort();
    assert_eq!(names, ["healthy", "older", "unversioned"]);
    let older = std::fs::read_to_string(folder.join("older.md")).expect("file");
    assert!(older.contains("enable-js"));
    let kept = std::fs::read_to_string(folder.join("newer.md")).expect("file");
    assert_eq!(kept, newer);
}
