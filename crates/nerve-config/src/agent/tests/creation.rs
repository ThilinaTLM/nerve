use super::*;
use crate::agent::testing::fixture;

struct AnyRules;

#[async_trait]
impl ChildPermission for AnyRules {
    async fn validate(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

fn request(parent: Option<&str>) -> CreationRequest {
    CreationRequest {
        project_id: "p".into(),
        parent_id: parent.map(str::to_owned),
        overrides: json!({
            "model": {"provider": "x", "modelId": "m"},
            "tools": {"subagents": {"enabled": true}},
            "subagents": {"explore": {"model": {"provider": "x", "modelId": "m"}}},
        }),
        instructions: Some("extra".into()),
        ..CreationRequest::default()
    }
}

#[tokio::test]
async fn a_lead_and_its_child_are_created_once_and_forked() {
    let f = fixture().await;
    let creation = Creation::new(f.service.clone(), None, Arc::new(AnyRules));
    creation.initialize("c1", &request(None)).await.unwrap();
    creation.initialize("c1", &request(None)).await.unwrap();
    let context = f.service.context("c1").await.unwrap().unwrap();
    assert_eq!(context["instructions"], "extra");

    let untrusted = creation.initialize("child1", &request(Some("c1"))).await;
    assert!(untrusted.is_err(), "a child needs a launch selection");
    let usable = creation.usable_profiles("c1").await.unwrap();
    let profile = usable.first().expect("a usable sub-agent profile");
    let application = creation.resolve_profile("c1", profile).await.unwrap();
    let child = CreationRequest {
        application: Some(application),
        overrides: Value::Null,
        ..request(Some("c1"))
    };
    creation.initialize("child1", &child).await.unwrap();
    let view = f.service.effective_view("child1").await.unwrap();
    assert_eq!(view["role"], "child", "{view}");

    creation.copy_documents("c1", "c2").await.unwrap();
    assert!(creation.copy_documents("c1", "c2").await.is_err());
}
