use std::collections::BTreeMap;

use nerve_contracts::{
    AgentConfigurationChangedNotice, AgentProfilesChangedNotice, ConversationDefaultsChangedNotice,
};
use nerve_extensions::catalog::Catalog as Extensions;
use nerve_extensions::quick::Registry as ScriptRegistry;
use nerve_tools::catalog::Catalog;

use super::*;

#[test]
fn every_configuration_notice_parses_its_public_schema() {
    let targets = [
        Target::User,
        Target::Project("proj_p".into()),
        Target::Conversation {
            project_id: "proj_p".into(),
            id: "conv_c".into(),
            child: false,
        },
    ];
    for target in &targets {
        let (_, data) = notice(Domain::Agent, target);
        nerve_contracts::normalize::<AgentConfigurationChangedNotice>(&data).unwrap();
        assert!(data["scope"].get("name").is_none());
        let (_, data) = notice(Domain::Profiles, target);
        nerve_contracts::normalize::<AgentProfilesChangedNotice>(&data).unwrap();
    }
    for target in &targets[..2] {
        let (_, data) = notice(Domain::ConversationDefaults, target);
        nerve_contracts::normalize::<ConversationDefaultsChangedNotice>(&data).unwrap();
    }
    let (_, data) = notice(Domain::Agent, &Target::User);
    assert_eq!(data, json!({"scope": {"scope": "user"}}));
}

/// Trust rule 3 (docs/architecture/trust.md): only the user decides. These operations of the
/// signed-in user's app record, withdraw or advance a decision.
const TRUST_MOVING: [&str; 18] = [
    "extensions.trustProject",
    "promptSuggestion.projectFile.trust",
    "configuration.decide",
    "permission.rule.save",
    "permission.rule.delete",
    "agentConfiguration.save",
    "agentConfiguration.repairApply",
    "agentProfiles.save",
    "agentProfiles.delete",
    "agentProfiles.reset",
    "extensions.save",
    "extensions.reset",
    "promptSuggestion.enabled.update",
    "promptSuggestion.create",
    "promptTemplate.save",
    "promptTemplate.delete",
    "mcp.servers.save",
    "mcp.servers.remove",
];

/// Operations whose name mentions trust, consent or approval but that decide nothing.
const NOT_TRUST_MOVING: [&str; 1] = ["configuration.review"];

fn operations() -> Vec<&'static str> {
    nerve_contracts::OPERATIONS
        .iter()
        .map(|spec| spec.method)
        .collect()
}

#[test]
fn every_trust_moving_operation_is_known_and_classified() {
    let catalog = operations();
    for operation in TRUST_MOVING.iter().chain(&NOT_TRUST_MOVING) {
        assert!(
            catalog.contains(operation),
            "{operation} is not an operation"
        );
    }
    let unclassified: Vec<&str> = catalog
        .into_iter()
        .filter(|operation| {
            let name = operation.to_lowercase();
            ["trust", "consent", "approv", "declin"]
                .iter()
                .any(|word| name.contains(word))
        })
        .filter(|operation| {
            !TRUST_MOVING.contains(operation) && !NOT_TRUST_MOVING.contains(operation)
        })
        .collect();
    assert_eq!(unclassified, Vec::<&str>::new());
}

#[test]
fn no_agent_tool_reaches_a_trust_moving_operation() {
    let tools = Catalog::new().unwrap().descriptors();
    assert!(!tools.is_empty());
    for tool in tools {
        let name = tool.name.as_str().unwrap_or_default().to_owned();
        assert!(!TRUST_MOVING.contains(&name.as_str()), "{name}");
    }
}

#[tokio::test]
async fn no_script_method_or_extension_screen_reaches_a_trust_moving_operation() {
    let composed = Extensions::new(None).unwrap().compose(None).await;
    let namespaces = nerve_extensions::host::namespaces(&composed.extensions);
    let registry = ScriptRegistry::new(|_| None, namespaces, BTreeMap::new()).unwrap();
    let mut scripts = registry.method_names();
    scripts.extend(registry.namespaces.iter().map(|space| space.id.clone()));
    assert!(scripts.iter().any(|id| id == "configuration.reload"));
    let screens: Vec<&str> = operations()
        .into_iter()
        .filter_map(|operation| operation.strip_prefix("extensions.ui."))
        .collect();
    assert!(!screens.is_empty());
    for operation in TRUST_MOVING {
        assert!(!scripts.iter().any(|id| id == operation), "{operation}");
        assert!(!screens.contains(&operation), "{operation}");
    }
}
