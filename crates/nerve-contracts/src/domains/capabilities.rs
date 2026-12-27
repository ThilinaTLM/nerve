#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Contract, Default)]
#[contract(strict)]
pub struct CapabilitySkills {
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    pub file: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    pub nerve: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(rename = "agentBrowser")]
    pub agent_browser: crate::Record<bool>,
    #[contract(keys(trim, len(min = 1, max = 256)))]
    #[contract(check = "domains::skill_overrides")]
    #[serde(
        rename = "browserValet",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub browser_valet: ::std::option::Option<crate::Record<bool>>,
}

string_enum!(CapabilityToggleToolName {
    PlanPresent = "plan_present",
    WebSearch = "web_search",
    WebFetch = "web_fetch",
    PythonExec = "python_exec",
    Subagents = "subagents",
    QuickScript = "quick_script",
});

string_enum!(CapabilityToolName {
    PlanPresent = "plan_present",
    WebSearch = "web_search",
    WebFetch = "web_fetch",
    PythonExec = "python_exec",
    Subagents = "subagents",
    QuickScript = "quick_script",
    Bash = "bash",
});
