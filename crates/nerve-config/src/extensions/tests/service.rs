use std::sync::Arc;

use async_trait::async_trait;

use super::*;
use crate::agent::testing::{Fixture, fixture};
use crate::ports::{ExtensionRef, PortResult};

struct Catalog;

#[async_trait]
impl ExtensionCatalog for Catalog {
    fn definitions(&self, _: Option<&Path>) -> Vec<Definition> {
        let text = |scopes: Value| json!({"type": "string", "label": "Name", "default": "none", "scopes": scopes});
        let any = json!(["user", "project", "conversation"]);
        let definition = |id: &str, fields: Value| Definition {
            id: id.into(),
            settings_version: 1,
            enabled_by_default: false,
            settings: schema::decode(&json!({"fields": fields})).unwrap(),
            migrations: Default::default(),
        };
        vec![
            definition("search", json!({"account": text(any.clone())})),
            definition("tracker", json!({"account": text(any.clone())})),
            definition("diagram", json!({"server": text(any)})),
            definition("private", json!({"token": text(json!(["user"]))})),
            definition(
                "kroki",
                json!({"server": {"type": "string", "label": "Server", "format": "url"}}),
            ),
        ]
    }
    fn generation(&self) -> u64 {
        0
    }
    async fn entries(
        &self,
        _: Option<&Path>,
    ) -> PortResult<Vec<nerve_contracts::ExtensionCatalogEntry>> {
        Ok(Vec::new())
    }
    async fn grant_consent(&self, _: ExtensionRef<'_>, _: &str) -> PortResult<String> {
        Ok("granted".into())
    }
    async fn reload(&self, _: Option<&str>) -> PortResult<()> {
        Ok(())
    }
}

struct Env {
    f: Fixture,
    settings: ExtensionSettings,
}

async fn env() -> Env {
    let f = fixture().await;
    let settings = ExtensionSettings::new(f.service.files().clone(), Arc::new(Catalog));
    Env { f, settings }
}

impl Env {
    async fn expected(&self, target: &Target) -> Expected {
        let read = self.settings.read(target).await.unwrap();
        Expected {
            revision: read.revision,
            digest: read.digest,
        }
    }

    async fn save(&self, target: &Target, id: &str, entry: Value) -> SaveOutcome {
        let save = SaveEntry {
            id: id.into(),
            enabled: entry["enabled"].as_bool(),
            settings: entry["settings"].as_object().cloned(),
            locked: serde_json::from_value(entry["locked"].clone()).unwrap_or_default(),
        };
        let expected = self.expected(target).await;
        self.settings.save(target, expected, &save).await.unwrap()
    }

    async fn put(&self, target: &Target, extensions: Value) -> String {
        let path = self.settings.read(target).await.unwrap().path;
        std::fs::create_dir_all(Path::new(&path).parent().unwrap()).unwrap();
        let document = json!({"schemaVersion": 1, "revision": 1, "extensions": extensions});
        std::fs::write(&path, document.to_string()).unwrap();
        self.settings.reload(target).await.unwrap();
        path
    }

    async fn stored(&self, target: &Target) -> Value {
        let path = self.settings.read(target).await.unwrap().path;
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    async fn resolve(&self, context: &Context, up_to: UpTo) -> Resolution {
        self.settings.resolve(context, up_to).await.unwrap()
    }
}

fn lead() -> Context {
    Context {
        project_id: Some("p".into()),
        ..Context::default()
    }
}

fn value<'a>(resolution: &'a Resolution, id: &str, key: &str) -> &'a str {
    let field = &resolution.extensions[id].fields[key];
    field.value.as_ref().and_then(Value::as_str).unwrap()
}

fn conversation(id: &str, child: bool) -> Target {
    Target::Conversation {
        id: id.into(),
        project_id: "p".into(),
        child,
    }
}

fn project() -> Target {
    Target::Project("p".into())
}

#[tokio::test]
async fn saves_are_revisioned_replace_one_entry_and_reset_removes_it() {
    let env = env().await;
    let user = Target::User;
    let first = env.save(
        &user,
        "search",
        json!({"enabled": true, "settings": {"account": "tav"}}),
    );
    assert!(matches!(first.await, SaveOutcome::Saved(_)));
    let stale = Expected {
        revision: 0,
        digest: MISSING.into(),
    };
    let save = SaveEntry {
        id: "search".into(),
        ..SaveEntry::default()
    };
    let outcome = env.settings.save(&user, stale, &save).await.unwrap();
    assert!(matches!(outcome, SaveOutcome::Conflict));
    env.save(&user, "diagram", json!({"settings": {"server": "s"}}))
        .await;
    let written = env.stored(&user).await;
    assert_eq!(written["revision"], 2);
    assert_eq!(written["extensions"].as_object().unwrap().len(), 2);
    let reset = |fields: &str| Some(vec![fields.to_owned()]);
    let expected = env.expected(&user).await;
    let outcome = env
        .settings
        .reset(&user, expected, "search", reset("enabled"));
    outcome.await.unwrap();
    let resolution = env.resolve(&Context::default(), UpTo::User).await;
    assert!(!resolution.extensions["search"].enabled);
    assert_eq!(value(&resolution, "search", "account"), "tav");
    let expected = env.expected(&user).await;
    let outcome = env
        .settings
        .reset(&user, expected, "search", reset("account"));
    outcome.await.unwrap();
    assert!(env.stored(&user).await["extensions"]["search"].is_null());
}

#[tokio::test]
async fn field_scopes_and_locks_are_refused() {
    let env = env().await;
    let entry = json!({"settings": {"token": "x"}});
    let scoped = env.save(&project(), "private", entry).await;
    assert!(matches!(scoped, SaveOutcome::Invalid(_)));
    let locked = json!({"settings": {"account": "mine"}, "locked": ["account"]});
    let target = conversation("c1", false);
    let locked = env.save(&target, "search", locked).await;
    assert!(matches!(locked, SaveOutcome::Invalid(_)));
}

#[tokio::test]
async fn a_project_file_is_used_only_when_trusted() {
    let env = env().await;
    let entry = |account: &str| json!({"search": {"version": 1, "settings": {"account": account}}});
    env.put(&Target::User, entry("mine")).await;
    let path = env.put(&project(), entry("team")).await;
    let codes = |r: &Resolution| r.diagnostics.iter().map(|d| d.code).collect::<Vec<_>>();
    let ignored = env.resolve(&lead(), UpTo::Project).await;
    assert_eq!(value(&ignored, "search", "account"), "mine");
    assert!(codes(&ignored).contains(&"project-needs-review"));

    let digest = env.expected(&project()).await.digest;
    let decision = serde_json::from_value(json!({
        "kind": "capabilities",
        "projectId": "p",
        "resourceKey": path,
        "contentDigest": to_trusted_digest(&digest),
        "status": "trusted",
    }))
    .unwrap();
    env.f
        .service
        .files()
        .trust
        .decide(decision, None)
        .await
        .unwrap();
    let used = env.resolve(&lead(), UpTo::Project).await;
    assert_eq!(value(&used, "search", "account"), "team");

    std::fs::write(&path, "{broken").unwrap();
    env.settings.reload(&project()).await.unwrap();
    let broken = env.resolve(&lead(), UpTo::Project).await;
    assert_eq!(value(&broken, "search", "account"), "mine");
    assert!(codes(&broken).contains(&"file-unavailable"));
}

#[tokio::test]
async fn profiles_recommend_below_the_conversation_and_require_above_it() {
    let env = env().await;
    let entry = |key: &str, value: &str| json!({"version": 1, "settings": {key: value}});
    env.put(
        &conversation("c1", false),
        json!({"search": entry("account", "chosen")}),
    )
    .await;
    let applied = json!({"name": "planning", "extensions": {
        "recommendations": {
            "search": entry("account", "recommended"),
            "diagram": entry("server", "rec"),
        },
        "requirements": {"tracker": entry("account", "required")},
    }});
    let context = Context {
        conversation_id: Some("c1".into()),
        applied_profile: Some(applied.clone()),
        ..lead()
    };
    let resolution = env.resolve(&context, UpTo::Conversation).await;
    assert_eq!(value(&resolution, "search", "account"), "chosen");
    assert_eq!(value(&resolution, "diagram", "server"), "rec");
    assert_eq!(value(&resolution, "tracker", "account"), "required");
    assert!(
        resolution.extensions["tracker"].fields["account"]
            .source
            .locked
    );
    assert_eq!(
        ExtensionSettings::locked_fields(Some(&applied), "tracker"),
        ["account"]
    );
}

#[tokio::test]
async fn a_child_resolves_from_its_frozen_file_alone_written_once() {
    let env = env().await;
    let entry = json!({"enabled": true, "settings": {"account": "u"}});
    env.save(&Target::User, "search", entry).await;
    let frozen = env
        .settings
        .freeze_entries(&env.resolve(&lead(), UpTo::Conversation).await, Some("p"));
    let child = conversation("child1", true);
    env.settings
        .freeze_for_child(&child, frozen.clone())
        .await
        .unwrap();
    let changed = json!({"enabled": true, "settings": {"account": "changed"}});
    env.save(&Target::User, "search", changed).await;
    let context = Context {
        child: true,
        conversation_id: Some("child1".into()),
        ..lead()
    };
    let resolution = env.resolve(&context, UpTo::Conversation).await;
    assert_eq!(value(&resolution, "search", "account"), "u");
    assert!(resolution.extensions["search"].enabled);
    assert!(env.settings.freeze_for_child(&child, frozen).await.is_err());
}

#[tokio::test]
async fn newer_entries_are_read_only_and_unknown_ones_survive_saves() {
    let env = env().await;
    let user = Target::User;
    let installed = json!({"version": 1, "settings": {"anything": true}});
    env.put(
        &user,
        json!({
            "search": {"version": 9, "settings": {"account": "future"}},
            "installed": installed,
        }),
    )
    .await;
    let outcome = env.save(&user, "search", json!({"settings": {"account": "mine"}}));
    assert!(matches!(outcome.await, SaveOutcome::ReadOnly(_)));
    env.save(&user, "diagram", json!({"enabled": false})).await;
    let written = env.stored(&user).await;
    assert_eq!(written["extensions"]["search"]["version"], 9);
    assert_eq!(written["extensions"]["installed"], installed);
    let resolution = env.resolve(&Context::default(), UpTo::User).await;
    let mut codes: Vec<_> = resolution.diagnostics.iter().map(|d| d.code).collect();
    codes.sort_unstable();
    assert_eq!(codes, ["newer-version", "unknown-extension"]);
}

#[tokio::test]
async fn invalid_entries_name_their_fields_and_urls_are_normalized() {
    let env = env().await;
    let user = Target::User;
    let bad = json!({"settings": {"server": "ftp://nope", "extra": 1}});
    let SaveOutcome::Invalid(issues) = env.save(&user, "kroki", bad).await else {
        panic!("saved");
    };
    let mut fields: Vec<_> = issues.iter().map(|issue| issue.field.clone()).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["extra", "server"]);
    let good = json!({"settings": {"server": "https://kroki.internal"}});
    env.save(&user, "kroki", good).await;
    let stored = env.stored(&user).await;
    let server = &stored["extensions"]["kroki"]["settings"]["server"];
    assert_eq!(server, "https://kroki.internal/");
}

#[tokio::test]
async fn a_corrupted_project_file_falls_back_to_the_user_with_a_diagnostic() {
    let env = env().await;
    let entry = json!({"search": {"version": 1, "settings": {"account": "mine"}}});
    env.put(&Target::User, entry.clone()).await;
    let path = env.put(&project(), entry).await;
    std::fs::write(&path, "{broken").unwrap();
    env.settings.reload(&project()).await.unwrap();
    let broken = env.resolve(&lead(), UpTo::Project).await;
    assert_eq!(value(&broken, "search", "account"), "mine");
    assert!(
        broken
            .diagnostics
            .iter()
            .any(|d| d.code == "file-unavailable")
    );
}

#[tokio::test]
async fn a_project_can_re_enable_what_the_user_turned_off_and_reset_follows_again() {
    let env = env().await;
    let off = env
        .save(&Target::User, "search", json!({"enabled": false}))
        .await;
    assert!(matches!(off, SaveOutcome::Saved(_)));
    let on = env
        .save(&project(), "search", json!({"enabled": true}))
        .await;
    assert!(matches!(on, SaveOutcome::Saved(_)));
    let layer = |r: &Resolution| r.extensions["search"].enabled_source.to_json()["layer"].clone();
    let resolved = env.resolve(&lead(), UpTo::Project).await;
    assert!(resolved.extensions["search"].enabled);
    assert_eq!(layer(&resolved), "project");
    let expected = env.expected(&project()).await;
    let target = project();
    let cleared = env.settings.reset(&target, expected, "search", None);
    assert!(matches!(cleared.await.unwrap(), SaveOutcome::Saved(_)));
    let resolved = env.resolve(&lead(), UpTo::Project).await;
    assert!(!resolved.extensions["search"].enabled);
    assert_eq!(layer(&resolved), "user");
}

#[test]
fn a_required_entry_locks_its_enablement_and_its_settings() {
    let applied = json!({"name": "planning", "extensions": {"requirements": {
        "tracker": {"version": 1, "enabled": true, "settings": {"account": "x"}},
    }}});
    assert_eq!(
        ExtensionSettings::locked_fields(Some(&applied), "tracker"),
        ["enabled", "account"]
    );
}
