//! The risk scale of a script. A script is approved as a whole; every SDK call is still
//! checked at run time against this ceiling.

use serde::{Deserialize, Serialize};

/// What a method declares it may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MethodRisk {
    None,
    Read,
    ExternalRead,
    Write,
    ExternalWrite,
    Destructive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptRisk {
    Read,
    ExternalRead,
    WorkspaceWrite,
    ExternalWrite,
    Destructive,
}

impl ScriptRisk {
    /// Workspace and external writes share a rank: either ceiling admits the other.
    fn rank(self) -> u8 {
        match self {
            Self::Read => 0,
            Self::ExternalRead => 1,
            Self::WorkspaceWrite | Self::ExternalWrite => 2,
            Self::Destructive => 3,
        }
    }

    pub fn within(self, ceiling: Self) -> bool {
        self.rank() <= ceiling.rank()
    }

    /// The riskier of two; on a rank tie `external_write` wins, so the result does not
    /// depend on order.
    pub fn higher(self, other: Self) -> Self {
        if self.rank() != other.rank() {
            return if self.rank() > other.rank() {
                self
            } else {
                other
            };
        }
        if other == Self::ExternalWrite {
            other
        } else {
            self
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ExternalRead => "external_read",
            Self::WorkspaceWrite => "workspace_write",
            Self::ExternalWrite => "external_write",
            Self::Destructive => "destructive",
        }
    }

    /// The words a message uses.
    pub fn describe(self) -> String {
        self.as_str().replace('_', " ")
    }
}

impl From<MethodRisk> for ScriptRisk {
    fn from(risk: MethodRisk) -> Self {
        match risk {
            MethodRisk::None | MethodRisk::Read => Self::Read,
            MethodRisk::ExternalRead => Self::ExternalRead,
            MethodRisk::Write => Self::WorkspaceWrite,
            MethodRisk::ExternalWrite => Self::ExternalWrite,
            MethodRisk::Destructive => Self::Destructive,
        }
    }
}
