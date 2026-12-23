//! The project's own agent settings per page (the web's
//! `state/project-page-diffs.ts`), for the overrides count.

use serde_json::Value;

use crate::composer::settings::escape;

/// Pages whose project overrides live in the project's `agent.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the other pages are not ported")
)]
pub enum OverridePage {
    General,
    Tools,
    Skills,
    SubAgents,
}

impl OverridePage {
    fn prefix(self) -> Option<&'static str> {
        match self {
            Self::General => None,
            Self::Tools => Some("/tools/"),
            Self::Skills => Some("/skills/"),
            Self::SubAgents => Some("/subagents/"),
        }
    }

    fn owns(self, pointer: &str) -> bool {
        match self.prefix() {
            Some(prefix) => pointer.starts_with(prefix),
            // General owns everything the other pages do not.
            None => !["/tools/", "/skills/", "/subagents/"]
                .iter()
                .any(|p| pointer.starts_with(p)),
        }
    }
}

/// Every setting of a sparse document by JSON pointer (the contracts'
/// `canonicalSettingsEntries`): model selections and bash auto-promotion are
/// single values.
pub fn canonical_entries(document: &Value) -> Vec<(String, &Value)> {
    fn walk<'a>(node: &'a Value, path: String, out: &mut Vec<(String, &'a Value)>) {
        let atomic = path == "/model"
            || path.ends_with("/model")
            || path == "/tools/bash/settings/autoPromotion";
        match node {
            Value::Object(map) if !atomic => {
                for (key, child) in map {
                    walk(child, format!("{path}/{}", escape(key)), out);
                }
            }
            _ => out.push((path, node)),
        }
    }
    let mut out = Vec::new();
    walk(document, String::new(), &mut out);
    out
}

/// The pointers below `/overrides` that sit on one page.
pub fn agent_override_pointers(overrides: &Value, page: OverridePage) -> Vec<String> {
    canonical_entries(overrides)
        .into_iter()
        .map(|(pointer, _)| pointer)
        .filter(|pointer| page.owns(pointer))
        .collect()
}

#[cfg(test)]
#[path = "tests/project_page_diffs.rs"]
mod tests;
