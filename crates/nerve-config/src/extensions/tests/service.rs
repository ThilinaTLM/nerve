use std::sync::Arc;

use async_trait::async_trait;

use super::*;
use crate::agent::testing::fixture;
use crate::ports::{ExtensionRef, PortResult};

struct Catalog;

#[async_trait]
impl ExtensionCatalog for Catalog {
    fn definitions(&self, _: Option<&Path>) -> Vec<Definition> {
        vec![Definition {
            id: "demo".into(),
            settings_version: 1,
            enabled_by_default: false,
            settings: schema::decode(&json!({
                "fields": {"name": {"type": "string", "label": "Name"}}
            }))
            .unwrap(),
            migrations: Default::default(),
        }]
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

#[tokio::test]
async fn saves_layer_and_a_child_keeps_frozen_values() {
    let f = fixture().await;
    let settings = ExtensionSettings::new(f.service.files().clone(), Arc::new(Catalog));
    let read = settings.read(&Target::User).await.unwrap();
    let expected = Expected {
        revision: read.revision,
        digest: read.digest,
    };
    let save = SaveEntry {
        id: "demo".into(),
        enabled: Some(true),
        settings: json!({"name": " a "}).as_object().cloned(),
        locked: Vec::new(),
    };
    let outcome = settings
        .save(&Target::User, expected.clone(), &save)
        .await
        .unwrap();
    assert!(matches!(outcome, SaveOutcome::Saved(_)));
    let outcome = settings.save(&Target::User, expected, &save).await.unwrap();
    assert!(matches!(outcome, SaveOutcome::Conflict));
    let context = Context {
        project_id: Some("p".into()),
        ..Context::default()
    };
    let resolution = settings
        .resolve(&context, UpTo::Conversation)
        .await
        .unwrap();
    assert!(resolution.extensions["demo"].enabled);
    let frozen = settings.freeze_entries(&resolution);
    assert_eq!(frozen["demo"]["settings"]["name"], "a");
    let child = Target::Conversation {
        id: "child1".into(),
        project_id: "p".into(),
        child: true,
    };
    settings
        .freeze_for_child(&child, frozen.clone())
        .await
        .unwrap();
    assert!(settings.freeze_for_child(&child, frozen).await.is_err());
}
