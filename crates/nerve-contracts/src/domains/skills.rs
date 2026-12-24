#[allow(unused_imports)]
use crate::*;
use nerve_contracts_derive::Contract;
use serde::{Deserialize, Serialize};

string_enum!(SkillSource {
    User = "user",
    Project = "project",
    Nerve = "nerve",
    AgentBrowser = "agentBrowser",
    BrowserValet = "browserValet",
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
pub struct AvailableSkill {
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    pub description: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "filePath")]
    pub file_path: ::std::string::String,
    pub source: SkillSource,
    #[serde(
        rename = "trustState",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub trust_state: ::std::option::Option<TrustState>,
    #[serde(
        rename = "changedSinceDecision",
        default,
        skip_serializing_if = "::std::option::Option::is_none"
    )]
    pub changed_since_decision: ::std::option::Option<crate::lit::True>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract, Default,
)]
pub struct SkillListResult {
    pub skills: ::std::vec::Vec<AvailableSkill>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SkillReviewRequest {
    #[contract(len(min = 1))]
    #[serde(rename = "projectId")]
    pub project_id: ::std::string::String,
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SkillReviewFile {
    #[contract(len(min = 1))]
    pub path: ::std::string::String,
    #[contract(int, range(min = 0))]
    pub bytes: u64,
    pub script: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Contract)]
#[contract(strict)]
pub struct SkillsSkillReview {
    #[contract(len(min = 1))]
    pub name: ::std::string::String,
    pub description: ::std::string::String,
    #[contract(len(min = 1))]
    pub folder: ::std::string::String,
    #[contract(len(min = 1))]
    #[serde(rename = "contentDigest")]
    pub content_digest: ::std::string::String,
    #[serde(rename = "trustState")]
    pub trust_state: TrustState,
    #[serde(rename = "changedSinceDecision")]
    pub changed_since_decision: bool,
    pub files: ::std::vec::Vec<SkillReviewFile>,
}

pub type SkillListResultSkillsItem = AvailableSkill;

pub type SkillReviewParams = SkillReviewRequest;

pub type SkillReviewResult = SkillsSkillReview;
