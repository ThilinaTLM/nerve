//! What the operation and event catalogs are made of.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// A protocol operation: its method name and its params and result types.
pub trait Operation {
    const METHOD: &'static str;
    const KIND: OperationKind;
    const SCOPE: InvocationScope;
    /// Results come from trusted code on both ends and are not validated.
    const TRUSTED_RESULT: bool;
    type Params: crate::Contract + Serialize + DeserializeOwned;
    type Result: Serialize + DeserializeOwned + Send + 'static;
}

/// A notification payload carried in `event.notify`.
pub trait Notice: DeserializeOwned {
    const TYPE: &'static str;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperationKind {
    Read,
    Mutation,
    AcceptedAsync,
}

/// Whether an operation needs a live protocol session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvocationScope {
    Stateless,
    Session,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationSpec {
    pub method: &'static str,
    pub kind: OperationKind,
    pub scope: InvocationScope,
    pub trusted_result: bool,
    /// The request may carry no `params`. `null` is never accepted.
    pub params_optional: bool,
}

/// A method, the schema of its params, and what the schema makes of a value.
pub type OperationParams = (
    &'static str,
    crate::shape::ShapeRef,
    fn(&serde_json::Value) -> Result<serde_json::Value, crate::Issues>,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Sequenced,
    Ephemeral,
}

/// How queued notices of one event combine for a slow client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coalescing {
    LatestByScope,
    ConcatDelta {
        field: &'static str,
        offset_field: Option<&'static str>,
        /// UTF-16 code units.
        max_chars: usize,
    },
}

/// Which bounds apply to a published payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guard {
    /// Small notices: byte, string and secret-key limits.
    Public,
    /// Payloads with model text: only a total byte ceiling.
    Content,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventSpec {
    pub name: &'static str,
    pub delivery: Delivery,
    pub supersedable: bool,
    /// Payload keys that identify what a notice is about.
    pub scope: &'static [&'static str],
    pub coalescing: Option<Coalescing>,
    pub guard: Guard,
}

/// A string that is not a value of the enum being parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownValue(pub String);

impl std::fmt::Display for UnknownValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown value {:?}", self.0)
    }
}

impl std::error::Error for UnknownValue {}
