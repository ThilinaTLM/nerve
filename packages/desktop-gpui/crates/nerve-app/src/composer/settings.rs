//! Agent settings as the daemon resolves them (`agentResolution`): the
//! effective `settings`, their `provenance` by JSON pointer (which profile
//! requirement locks a field) and sparse override documents edited by
//! pointer. Pure functions over JSON, mirroring the web composer.

use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ModelRef {
    pub provider: String,
    pub model_id: String,
}

impl ModelRef {
    pub fn to_json(&self) -> Value {
        json!({ "provider": self.provider, "modelId": self.model_id })
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            provider: value.get("provider")?.as_str()?.to_string(),
            model_id: value.get("modelId")?.as_str()?.to_string(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ThinkingLevel {
    Off,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ThinkingLevel {
    pub const ALL: [ThinkingLevel; 7] = [
        Self::Off,
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.key() == key)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Minimal => "Minimal",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::XHigh => "XHigh",
            Self::Max => "Max",
        }
    }

    /// The toolbar suffix, as in "Claude Opus (M)".
    pub fn short_label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Minimal => "Mi",
            Self::Low => "L",
            Self::Medium => "M",
            Self::High => "H",
            Self::XHigh => "XH",
            Self::Max => "Max",
        }
    }

    /// The nearest supported level at or below `self`, else the lowest
    /// supported one (the web's `clampThinkingLevelForModel`).
    pub fn clamp_to(self, supported: &[ThinkingLevel]) -> ThinkingLevel {
        if supported.is_empty() || supported.contains(&self) {
            return if supported.is_empty() {
                Self::Off
            } else {
                self
            };
        }
        supported
            .iter()
            .copied()
            .filter(|level| *level <= self)
            .max()
            .or_else(|| supported.iter().copied().min())
            .unwrap_or(Self::Off)
    }
}

/// Skill override bucket by skill source (`skillOverrideKind`).
pub fn skill_kind(source: &str) -> &str {
    match source {
        "user" | "project" => "file",
        other => other,
    }
}

/// RFC 6901 escaping of one pointer segment.
pub fn escape(segment: &str) -> String {
    segment.replace('~', "~0").replace('/', "~1")
}

fn segments(pointer: &str) -> impl Iterator<Item = String> + '_ {
    pointer
        .split('/')
        .skip(1)
        .map(|s| s.replace("~1", "/").replace("~0", "~"))
}

/// A resolved agent configuration.
#[derive(Clone, Debug, Default)]
pub struct Resolution {
    pub settings: Value,
    provenance: Map<String, Value>,
    diagnostics: Vec<String>,
}

impl Resolution {
    /// From an `agentResolution` object (`{settings, provenance, diagnostics}`).
    pub fn from_json(value: &Value) -> Self {
        Self {
            settings: value.get("settings").cloned().unwrap_or(json!({})),
            provenance: value
                .get("provenance")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
            diagnostics: value
                .get("diagnostics")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(|d| d.get("code")?.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    pub fn model(&self) -> Option<ModelRef> {
        ModelRef::from_json(self.settings.get("model")?)
    }

    pub fn reasoning(&self) -> ThinkingLevel {
        self.settings
            .get("reasoningLevel")
            .and_then(Value::as_str)
            .and_then(ThinkingLevel::from_key)
            .unwrap_or(ThinkingLevel::Off)
    }

    pub fn permission(&self) -> String {
        self.settings
            .get("permissionRuleSetId")
            .and_then(Value::as_str)
            .unwrap_or("autonomous")
            .to_string()
    }

    pub fn skill_enabled(&self, kind: &str, name: &str) -> bool {
        let skills = &self.settings["skills"];
        skills[kind][name]
            .as_bool()
            .or_else(|| skills["defaults"][kind].as_bool())
            .unwrap_or(false)
    }

    pub fn subagent_enabled(&self, name: &str, default: bool) -> bool {
        self.settings["subagents"][name]["enabled"]
            .as_bool()
            .unwrap_or(default)
    }

    /// The delegation switch (`tools.subagents`); `None` when the resolved
    /// tools do not offer it (sub-agents of a sub-agent).
    pub fn delegation(&self) -> Option<bool> {
        let tool = self.settings.get("tools")?.get("subagents")?;
        Some(tool["enabled"].as_bool() == Some(true))
    }

    /// The profile whose requirement controls `pointer`, if any.
    pub fn locked_by(&self, pointer: &str) -> Option<String> {
        let entry = self.provenance.get(pointer)?;
        (entry["source"].as_str() == Some("requirement"))
            .then(|| entry["profile"].as_str().unwrap_or("profile").to_string())
    }

    pub fn has_diagnostic(&self, code: &str) -> bool {
        self.diagnostics.iter().any(|d| d == code)
    }
}

/// Sets `value` at `pointer` (e.g. `/skills/file/review`) in a sparse
/// override document, creating objects on the way.
pub fn set_pointer(document: &mut Value, pointer: &str, value: Value) {
    let mut node = document;
    let parts: Vec<String> = segments(pointer).collect();
    for (i, part) in parts.iter().enumerate() {
        if !node.is_object() {
            *node = json!({});
        }
        let map = node.as_object_mut().expect("object");
        if i + 1 == parts.len() {
            map.insert(part.clone(), value);
            return;
        }
        node = map.entry(part.clone()).or_insert_with(|| json!({}));
    }
}

/// Removes `pointer` and any objects it leaves empty.
pub fn remove_pointer(document: &mut Value, pointer: &str) {
    fn remove(node: &mut Value, parts: &[String]) {
        let Some(map) = node.as_object_mut() else {
            return;
        };
        match parts {
            [] => {}
            [last] => {
                map.remove(last);
            }
            [first, rest @ ..] => {
                if let Some(child) = map.get_mut(first) {
                    remove(child, rest);
                    if child.as_object().is_some_and(Map::is_empty) {
                        map.remove(first);
                    }
                }
            }
        }
    }
    let parts: Vec<String> = segments(pointer).collect();
    remove(document, &parts);
}

/// Every leaf pointer of a sparse document, as `/overrides/...` reset paths.
/// `model` objects are leaves, like the daemon's canonical entries.
pub fn override_paths(document: &Value) -> Vec<String> {
    fn walk(node: &Value, path: String, out: &mut Vec<String>) {
        match node {
            Value::Object(map) if !path.ends_with("/model") => {
                for (key, child) in map {
                    walk(child, format!("{path}/{}", escape(key)), out);
                }
            }
            _ if !path.is_empty() => out.push(format!("/overrides{path}")),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(document, String::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_resolved_settings_and_locks() {
        let r = Resolution::from_json(&json!({
            "settings": {
                "model": {"provider": "anthropic", "modelId": "opus"},
                "reasoningLevel": "medium",
                "skills": {"file": {"review": true}, "defaults": {"nerve": true}},
                "subagents": {"scout": {"enabled": false}},
                "tools": {"subagents": {"enabled": true}}
            },
            "provenance": {
                "/reasoningLevel": {"source": "requirement", "profile": "planning"},
                "/model": {"source": "recommendation", "profile": "coding"}
            },
            "diagnostics": [{"code": "reasoning-adjusted", "pointer": "/reasoningLevel"}]
        }));
        assert_eq!(r.model().unwrap().model_id, "opus");
        assert_eq!(r.reasoning(), ThinkingLevel::Medium);
        assert_eq!(r.permission(), "autonomous");
        assert!(r.skill_enabled("file", "review"));
        assert!(r.skill_enabled("nerve", "anything"));
        assert!(!r.skill_enabled("file", "other"));
        assert!(!r.subagent_enabled("scout", true));
        assert!(r.subagent_enabled("helper", true));
        assert_eq!(r.delegation(), Some(true));
        assert_eq!(r.locked_by("/reasoningLevel").as_deref(), Some("planning"));
        assert_eq!(r.locked_by("/model"), None);
        assert!(r.has_diagnostic("reasoning-adjusted"));
    }

    #[test]
    fn edits_sparse_documents_by_pointer() {
        let mut doc = json!({});
        set_pointer(&mut doc, "/skills/file/a~1b", json!(true));
        set_pointer(&mut doc, "/model", json!({"provider": "p", "modelId": "m"}));
        assert_eq!(doc["skills"]["file"]["a/b"], json!(true));
        let mut paths = override_paths(&doc);
        paths.sort();
        assert_eq!(paths, ["/overrides/model", "/overrides/skills/file/a~1b"]);
        remove_pointer(&mut doc, "/skills/file/a~1b");
        assert_eq!(doc, json!({"model": {"provider": "p", "modelId": "m"}}));
    }

    #[test]
    fn clamps_thinking_levels() {
        use ThinkingLevel::*;
        assert_eq!(High.clamp_to(&[Off, Low, Medium]), Medium);
        assert_eq!(Minimal.clamp_to(&[Low, High]), Low);
        assert_eq!(Max.clamp_to(&[]), Off);
        assert_eq!(Low.clamp_to(&[Off, Low]), Low);
    }
}
