//! The project file types this crate owns. Launch definitions belong to the workbench services.

use std::sync::Arc;

use nerve_contracts::{
    AgentPreferences, ConversationDefaults, ExtensionsDocument, LeadSettingsOverrides,
    PermissionOverlayDocument, ProfileDefinition, TrustedResourceKind,
};
use serde_json::{Value, json};

use super::convert::{self, MOVED_KEYS_NOTICE, rules};
use super::{ProjectType, Unusable};
use crate::schema::{self, Issue, Issues};

type Step = fn(u64, Value) -> Result<Value, Unusable>;
type Validate = Arc<dyn Fn(&Value) -> Result<Value, Unusable> + Send + Sync>;
type Notice = fn(&Value) -> Option<String>;

struct Definition {
    id: String,
    label: String,
    reset_description: String,
    fallback_description: Option<&'static str>,
    path: String,
    current_version: u64,
    version: (&'static str, u64),
    trust_kind: Option<TrustedResourceKind>,
    migrate: Step,
    validate: Validate,
    fallback: Value,
    notice: Notice,
    legacy_files: &'static [&'static str],
}

impl ProjectType for Definition {
    fn id(&self) -> &str {
        &self.id
    }
    fn label(&self) -> &str {
        &self.label
    }
    fn reset_description(&self) -> &str {
        &self.reset_description
    }
    fn fallback_description(&self) -> Option<&str> {
        self.fallback_description
    }
    fn path(&self) -> &str {
        &self.path
    }
    fn current_version(&self) -> u64 {
        self.current_version
    }
    fn version(&self) -> (&str, u64) {
        self.version
    }
    fn trust_kind(&self) -> Option<TrustedResourceKind> {
        self.trust_kind
    }
    fn migrate(&self, version: u64, value: Value) -> Result<Value, Unusable> {
        (self.migrate)(version, value)
    }
    fn validate(&self, value: &Value) -> Result<Value, Unusable> {
        (self.validate)(value)
    }
    fn fallback(&self) -> Value {
        self.fallback.clone()
    }
    fn reset(&self) -> Option<Value> {
        None
    }
    fn upgrade_notice(&self, raw: &Value) -> Option<String> {
        (self.notice)(raw)
    }
    fn legacy_files(&self) -> Vec<String> {
        self.legacy_files
            .iter()
            .map(|&name| name.to_owned())
            .collect()
    }
}

fn no_step(version: u64, _: Value) -> Result<Value, Unusable> {
    Err(Unusable(format!(
        "Missing migration {version} -> {}",
        version + 1
    )))
}

fn no_notice(_: &Value) -> Option<String> {
    None
}

/// The literal chain version of a file whose document schema has no such field, and the rest.
fn versioned(value: &Value, version: u64) -> Result<Value, Issues> {
    if value["version"].as_f64() != Some(version as f64) {
        return Err(Issues(vec![Issue::custom(
            &["version"],
            format!("Invalid input: expected {version}"),
        )]));
    }
    Ok(match value.as_object() {
        Some(object) => convert::without(object, "version").into(),
        None => value.clone(),
    })
}

fn with_version(mut document: Value, version: u64) -> Value {
    document["version"] = version.into();
    document
}

fn expect(value: &Value, field: &str, version: u64) -> Result<(), Unusable> {
    if value[field].as_f64() == Some(version as f64) {
        return Ok(());
    }
    Err(Issues(vec![Issue::custom(
        &[field],
        format!("Invalid input: expected {version}"),
    )])
    .into())
}

pub fn agent_settings() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "agent-settings".into(),
        label: "Project agent settings".into(),
        reset_description: "Remove this override file; lower-precedence agent settings will apply."
            .into(),
        fallback_description: Some(
            "Lower-precedence agent settings apply while this override is unavailable.",
        ),
        path: "config/agent.json".into(),
        current_version: 2,
        version: ("version", 1),
        trust_kind: Some(TrustedResourceKind::Capabilities),
        migrate: |_, value| {
            Ok(with_version(
                convert::drop_moved_from_overrides(&value).0,
                2,
            ))
        },
        validate: Arc::new(|value| {
            let document = versioned(value, 2)?;
            Ok(with_version(
                schema::normalize::<AgentPreferences>(&document)?,
                2,
            ))
        }),
        fallback: json!({"version": 2, "schemaVersion": 1, "revision": 0, "overrides": {}}),
        notice: |raw| {
            let dropped = convert::drop_moved_from_overrides(raw).1;
            (!dropped.is_empty()).then(|| MOVED_KEYS_NOTICE.to_owned())
        },
        legacy_files: &["config/harness.json", "config/integrations.json"],
    })
}

pub fn conversation_defaults() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "conversation-defaults".into(),
        label: "Project conversation defaults".into(),
        reset_description:
            "Remove this override file; lower-precedence conversation defaults will apply.".into(),
        fallback_description: Some(
            "Lower-precedence conversation defaults apply while this override is unavailable.",
        ),
        path: "config/conversation-defaults.json".into(),
        current_version: 1,
        version: ("schemaVersion", 1),
        trust_kind: None,
        migrate: no_step,
        validate: Arc::new(|value| Ok(schema::normalize::<ConversationDefaults>(value)?)),
        fallback: json!({"schemaVersion": 1, "revision": 0, "overrides": {}}),
        notice: no_notice,
        legacy_files: &["config/harness.json"],
    })
}

pub fn subagent_catalog() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "subagents".into(),
        label: "Project subagents".into(),
        reset_description: "Remove the invalid project subagent catalog; valid individual profile files will be preserved.".into(),
        fallback_description: None,
        path: "config/subagents.json".into(),
        current_version: 2,
        version: ("version", 1),
        trust_kind: Some(TrustedResourceKind::AgentProfile),
        migrate: |_, value| {
            let catalog = convert::legacy_subagent_catalog(&value).map_err(Unusable)?;
            Ok(with_version(catalog, 2))
        },
        validate: Arc::new(|value| {
            expect(value, "version", 2)?;
            expect(value, "schemaVersion", 1)?;
            let known = ["version", "schemaVersion", "profiles"];
            let extra = value
                .as_object()
                .is_some_and(|o| o.keys().any(|key| !known.contains(&key.as_str())));
            if extra || !value["profiles"].is_object() {
                return Err(Unusable("Invalid project subagent catalog".into()));
            }
            Ok(json!({"version": 2, "schemaVersion": 1, "profiles": value["profiles"]}))
        }),
        fallback: json!({"version": 2, "schemaVersion": 1, "profiles": {}}),
        notice: no_notice,
        legacy_files: &["subagents/*.md"],
    })
}

/// The project capabilities document: `overrides` holds only `tools` and `skills`.
fn validate_capabilities(value: &Value) -> Result<Value, Unusable> {
    expect(value, "schemaVersion", 4)?;
    let outside = |value: &Value, keys: &[&str]| {
        value
            .as_object()
            .is_none_or(|o| o.keys().any(|key| !keys.contains(&key.as_str())))
    };
    if outside(value, &["schemaVersion", "overrides"])
        || outside(&value["overrides"], &["tools", "skills"])
    {
        return Err(Unusable("Invalid project capabilities".into()));
    }
    let overrides = schema::normalize::<LeadSettingsOverrides>(&value["overrides"])?;
    Ok(json!({"schemaVersion": 4, "overrides": overrides}))
}

pub fn capabilities() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "capabilities".into(),
        label: "Project capabilities".into(),
        reset_description:
            "Remove this override file; lower-precedence capability settings will apply.".into(),
        fallback_description: Some(
            "Lower-precedence capability settings apply while this override is unavailable.",
        ),
        path: "config/capabilities.json".into(),
        current_version: 4,
        version: ("schemaVersion", 2),
        trust_kind: Some(TrustedResourceKind::Capabilities),
        migrate: |version, value| {
            if version == 2 {
                return convert::migrate_capabilities_v2(&value).map_err(Unusable);
            }
            let mut next = convert::drop_moved_from_overrides(&value).0;
            next["schemaVersion"] = 4.into();
            Ok(next)
        },
        validate: Arc::new(validate_capabilities),
        fallback: json!({"schemaVersion": 4, "overrides": {}}),
        notice: |raw| {
            // v2 files keep `tools` at the root, v3 under `overrides`.
            let root = raw["tools"]
                .as_object()
                .is_some_and(|tools| !convert::without_moved_tool_keys(tools).1.is_empty());
            (root || !convert::drop_moved_from_overrides(raw).1.is_empty())
                .then(|| MOVED_KEYS_NOTICE.to_owned())
        },
        legacy_files: &[],
    })
}

pub fn extensions() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "extensions".into(),
        label: "Project extensions".into(),
        reset_description: "Remove this override file; user extension settings will apply.".into(),
        fallback_description: Some(
            "User extension settings apply while this override is unavailable.",
        ),
        path: "config/extensions.json".into(),
        current_version: 1,
        version: ("schemaVersion", 1),
        trust_kind: Some(TrustedResourceKind::Capabilities),
        migrate: no_step,
        validate: Arc::new(|value| Ok(schema::normalize::<ExtensionsDocument>(value)?)),
        fallback: json!({"schemaVersion": 1, "revision": 0, "extensions": {}}),
        notice: no_notice,
        legacy_files: &[],
    })
}

/// A project profile file; the name must equal the file name. A bad file hides the name.
pub fn profile(name: &str) -> Result<Arc<dyn ProjectType>, Unusable> {
    let valid = (1..=32).contains(&name.len())
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        });
    if !valid {
        return Err(Unusable(format!("Invalid profile name: {name}")));
    }
    let expected = name.to_owned();
    Ok(Arc::new(Definition {
        id: format!("agent-profile:{name}"),
        label: format!("Agent profile: {name}"),
        reset_description: format!(
            "Remove the project profile {name}; other profile entries will be preserved."
        ),
        fallback_description: Some(
            "This entry is hidden and does not fall through to a lower-precedence profile.",
        ),
        path: format!("agent-profiles/{name}.json"),
        current_version: 3,
        version: ("version", 1),
        trust_kind: Some(TrustedResourceKind::AgentProfile),
        migrate: |version, value| {
            if version == 1 {
                let next = convert::convert_profile_document(&value).map_err(Unusable)?;
                return Ok(with_version(next, 2));
            }
            Ok(with_version(convert::drop_moved_from_profile(&value).0, 3))
        },
        validate: Arc::new(move |value| {
            let profile = schema::normalize::<ProfileDefinition>(&versioned(value, 3)?)?;
            if profile["name"] != expected.as_str() {
                return Err(Unusable("Profile name differs from filename".into()));
            }
            Ok(with_version(profile, 3))
        }),
        fallback: Value::Null,
        notice: |raw| {
            let dropped = convert::drop_moved_from_profile(raw).1;
            (!dropped.is_empty()).then(|| MOVED_KEYS_NOTICE.to_owned())
        },
        legacy_files: &[],
    }))
}

/// Only user overlays may hold guardrails, and a project may not allow access to Nerve's own
/// folders.
pub fn check_overlay_origin(origin: &str, document: &Value) -> Result<(), Issues> {
    let mut issues = Vec::new();
    let overlays = document["overlays"].as_array().into_iter().flatten();
    for (i, overlay) in overlays.enumerate().filter(|_| origin != "user") {
        let rules = overlay["rules"].as_array().into_iter().flatten();
        for (j, rule) in rules.enumerate() {
            let (i, j) = (i.to_string(), j.to_string());
            if rule["enforcement"] == "guardrail" {
                issues.push(Issue::custom(
                    &["overlays", &i, "rules", &j, "enforcement"],
                    format!("{origin} overlays may contain only overridable rules."),
                ));
            }
            let nerve = |root: &Value| root == "nerve_home" || root == "nerve_data";
            if origin == "project"
                && rule["decision"] == "allow"
                && (nerve(&rule["when"]["primaryTarget"]["root"])
                    || nerve(&rule["when"]["targets"]["matcher"]["root"]))
            {
                issues.push(Issue::custom(
                    &["overlays", &i, "rules", &j, "when"],
                    "Project overlays cannot grant broad Nerve-owned root access.",
                ));
            }
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(Issues(issues))
    }
}

fn permission_step(version: u64, value: Value) -> Result<Value, Unusable> {
    let next = match version {
        1 => {
            let mut document = match value.as_object() {
                Some(object) => convert::without(object, "version").into(),
                None => value,
            };
            // The rename of the planning selector applies only to a current document.
            if let Ok(parsed) = schema::normalize::<PermissionOverlayDocument>(&document) {
                document = rules::map_overlay_rules(&parsed, &mut |list| {
                    let mut list = list.to_vec();
                    for rule in &mut list {
                        if let Some(names) = rule["when"]["toolNames"].as_array_mut() {
                            for name in names.iter_mut().filter(|n| **n == "plan_mode_present") {
                                *name = "plan_present".into();
                            }
                        }
                    }
                    Ok((list, true))
                })
                .map_err(Unusable)?;
            }
            document
        }
        2 => rules::map_overlay_rules(&value, &mut |list| {
            rules::convert_removed_tool_rules(list, &mut |_| {})
        })
        .map_err(Unusable)?,
        _ => rules::map_overlay_rules(&value, &mut |list| {
            Ok(rules::drop_launch_tool_rules(list, &mut |_| {}))
        })
        .map_err(Unusable)?,
    };
    Ok(with_version(next, version + 1))
}

fn permission_notice(raw: &Value) -> Option<String> {
    let mut reasons: Vec<String> = Vec::new();
    let mut converted = false;
    let _ = rules::map_overlay_rules(raw, &mut |list| {
        let result = rules::convert_removed_tool_rules(list, &mut |reason| {
            let reason = format!("{reason}.");
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        })?;
        converted |= result.1;
        Ok(result)
    });
    let mut notices = Vec::new();
    if converted {
        let tail = if reasons.is_empty() {
            String::new()
        } else {
            format!(" {}", reasons.join(" "))
        };
        notices.push(format!(
            "Permission rules for the removed Jira, Confluence, diagram and image tools were converted to quick_script operation rules.{tail}"
        ));
    }
    let mut launch: Vec<String> = Vec::new();
    let _ = rules::map_overlay_rules(raw, &mut |list| {
        Ok(rules::drop_launch_tool_rules(list, &mut |reason| {
            if !launch.contains(&reason) {
                launch.push(reason);
            }
        }))
    });
    notices.extend(launch);
    (!notices.is_empty()).then(|| notices.join(" "))
}

/// A current project overlay, without its file version.
pub fn project_overlay(value: &Value) -> Result<Value, Issues> {
    let document = schema::normalize::<PermissionOverlayDocument>(&versioned(value, 4)?)?;
    check_overlay_origin("project", &document)?;
    let deprecated = document["overlays"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|overlay| {
            overlay["rules"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|rule| {
                    rule["when"]["toolNames"]
                        .as_array()
                        .is_some_and(|names| names.iter().any(|name| name == "plan_mode_present"))
                })
        });
    if deprecated {
        return Err(Issues(vec![Issue::custom(
            &[],
            "Deprecated planning selector in current permission overlay".to_owned(),
        )]));
    }
    Ok(document)
}

pub fn permissions() -> Arc<dyn ProjectType> {
    Arc::new(Definition {
        id: "permission-overlay".into(),
        label: "Project permissions".into(),
        reset_description: "Remove this overlay that is blocking tool execution; user-level policy will apply. Model-only replies remain available.".into(),
        fallback_description: Some("The overlay on disk is not applied. If an earlier version was loaded, it stays in use; otherwise tool execution is blocked in this project until the overlay is fixed or reset. Model-only replies remain available."),
        path: "config/permissions.json".into(),
        current_version: 4,
        version: ("version", 1),
        trust_kind: Some(TrustedResourceKind::Permissions),
        migrate: permission_step,
        validate: Arc::new(|value| Ok(with_version(project_overlay(value)?, 4))),
        fallback: json!({"schemaVersion": 2, "version": 4, "overlays": []}),
        notice: permission_notice,
        legacy_files: &[],
    })
}

/// The registered types of this crate, one per fixed file.
pub fn builtin() -> [Arc<dyn ProjectType>; 6] {
    [
        agent_settings(),
        conversation_defaults(),
        capabilities(),
        extensions(),
        subagent_catalog(),
        permissions(),
    ]
}

#[cfg(test)]
#[path = "tests/types.rs"]
mod tests;
