//! The protocol operations of this crate's services. Params arrive checked
//! against their contract; the registry detaches everything that is not a read.

pub mod files;
pub mod git;
pub mod projects;

use nerve_contracts::ApiError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::ServiceError;

pub(crate) fn failed(error: ServiceError) -> ApiError {
    let failed = ApiError::new(error.status, error.code, error.message);
    match error.details.as_deref() {
        Some(Value::Object(details)) => failed.details(details.clone()),
        _ => failed,
    }
}

/// The wire shape of what a service returned.
pub(crate) fn shaped<T: DeserializeOwned>(value: impl Serialize) -> Result<T, ApiError> {
    serde_json::to_value(value)
        .and_then(serde_json::from_value)
        .map_err(|error| ApiError::internal(error.to_string()))
}
