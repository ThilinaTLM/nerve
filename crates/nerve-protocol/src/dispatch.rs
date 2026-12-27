//! Turns a request into a handler call: the checks in their order, and how
//! each channel reports failures.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use futures::future::{BoxFuture, FutureExt};
use nerve_contracts::{
    ApiError, ApiErrorKind, CONVERSATION_METHODS, ErrorData, InvocationScope, NerveErrorCode,
    OPERATIONS, OperationKind, OperationSpec, PeerRole, RequestData,
};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::ports::{Ctx, Handler, OperationRegistry, RegisterError};

/// The two WebSocket channels. HTTP serves the workbench operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Workbench,
    Conversations,
}

impl Channel {
    pub fn serves(self, method: &str) -> bool {
        CONVERSATION_METHODS.contains(&method) == (self == Self::Conversations)
    }

    /// What a session of this channel advertises.
    pub fn capabilities(self) -> Vec<String> {
        [
            "encoding.json",
            "event.notify",
            crate::STREAM_SUBSCRIPTION_CAPABILITY,
        ]
        .into_iter()
        .map(String::from)
        .chain(
            OPERATIONS
                .iter()
                .filter(|spec| self.serves(spec.method))
                .map(|spec| format!("operation.{}", spec.method)),
        )
        .collect()
    }
}

/// The handlers of all operations.
#[derive(Default)]
pub struct Operations {
    handlers: HashMap<&'static str, Handler>,
}

impl Operations {
    pub fn new() -> Self {
        Self::default()
    }

    /// Operations without a handler. A complete server has none.
    pub fn missing(&self) -> Vec<&'static str> {
        OPERATIONS
            .iter()
            .map(|spec| spec.method)
            .filter(|method| !self.handlers.contains_key(method))
            .collect()
    }
}

impl OperationRegistry for Operations {
    fn add(&mut self, method: &'static str, handler: Handler) -> Result<(), RegisterError> {
        match self.handlers.entry(method) {
            std::collections::hash_map::Entry::Occupied(_) => Err(RegisterError::Duplicate(method)),
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(handler);
                Ok(())
            }
        }
    }
}

/// An accepted request: what it is and the call that answers it.
pub struct Call {
    pub spec: &'static OperationSpec,
    pub run: BoxFuture<'static, Result<Value, ErrorData>>,
}

impl Call {
    /// Reads run beside each other; everything else runs in arrival order.
    pub fn is_read(&self) -> bool {
        self.spec.kind == OperationKind::Read
    }
}

#[derive(Clone)]
pub struct Dispatcher {
    operations: Arc<Operations>,
    channel: Channel,
}

/// Where a request came from.
pub struct Caller<'a> {
    pub target: PeerRole,
    pub session: bool,
    /// `None` accepts every operation (HTTP).
    pub capabilities: Option<&'a [String]>,
}

impl Dispatcher {
    pub fn new(operations: Arc<Operations>, channel: Channel) -> Self {
        Self {
            operations,
            channel,
        }
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    /// Checks a request: shape, session, target, capability, params, handler.
    pub fn prepare(&self, data: &Value, caller: &Caller<'_>, ctx: Ctx) -> Result<Call, ErrorData> {
        let invalid = || failure(NerveErrorCode::ValidationFailed, "Invalid request data");
        let request = RequestData::deserialize(data).map_err(|_| invalid())?;
        let method = request.method.as_str();
        let spec = OPERATIONS
            .iter()
            .find(|spec| spec.method == method)
            .ok_or_else(invalid)?;
        let method = spec.method;
        if spec.scope == InvocationScope::Session && !caller.session {
            return Err(failure(
                NerveErrorCode::SessionRequired,
                format!("Operation {method} requires a live protocol session"),
            ));
        }
        if caller.target != PeerRole::WorkbenchServer {
            return Err(failure(
                NerveErrorCode::AuthForbidden,
                format!("Operation {method} cannot target {}", caller.target),
            ));
        }
        let capability = format!("operation.{method}");
        if caller
            .capabilities
            .is_some_and(|accepted| !accepted.contains(&capability))
        {
            return Err(failure(
                NerveErrorCode::CapabilityRequired,
                format!("Operation {method} requires capability {capability}"),
            ));
        }
        let handler = self
            .operations
            .handlers
            .get(method)
            .filter(|_| self.channel.serves(method))
            .ok_or_else(|| {
                failure(
                    NerveErrorCode::MethodNotFound,
                    format!("No handler registered for {method}"),
                )
            })?;
        // `params: null` reads as absent in `RequestData`; no schema takes it.
        let params = data.get("params").cloned();
        let call = handler(ctx, params).map_err(|_| {
            failure(
                NerveErrorCode::DomainValidationFailed,
                format!("Invalid parameters for {method}"),
            )
        })?;
        let channel = self.channel;
        let run = AssertUnwindSafe(call)
            .catch_unwind()
            .map(move |outcome| {
                outcome
                    .unwrap_or_else(|_| Err(ApiError::internal("Operation failed")))
                    .map_err(|error| translate(&error, channel))
            })
            .boxed();
        Ok(Call { spec, run })
    }
}

fn failure(code: NerveErrorCode, message: impl Into<String>) -> ErrorData {
    ErrorData {
        code,
        message: message.into(),
        retryable: false,
        close: None,
        details: None,
        recovery: None,
    }
}

/// The wire error of a handler failure on `channel`.
pub fn translate(error: &ApiError, channel: Channel) -> ErrorData {
    match channel {
        Channel::Workbench => {
            let mut data = error.to_wire();
            if error.kind == ApiErrorKind::Validation {
                data.details = data.details.map(|details| redact_object(&details));
            }
            data
        }
        // The conversations channel only tells these three apart.
        Channel::Conversations => failure(
            match error.kind {
                ApiErrorKind::MissingAsset => NerveErrorCode::ResourceNotFound,
                ApiErrorKind::Validation => NerveErrorCode::DomainValidationFailed,
                ApiErrorKind::Domain | ApiErrorKind::Unexpected => NerveErrorCode::InternalError,
            },
            error.message.clone(),
        ),
    }
}

const SECRET_KEYS: [&str; 11] = [
    "authorization",
    "cookie",
    "token",
    "apikey",
    "api_key",
    "password",
    "passwd",
    "secret",
    "credential",
    "private_key",
    "private-key",
];

fn redact_object(object: &Map<String, Value>) -> Map<String, Value> {
    object
        .iter()
        .map(|(key, child)| (key.clone(), redact_entry(key, child, 1)))
        .collect()
}

fn redact_entry(key: &str, value: &Value, depth: u32) -> Value {
    let key = key.to_ascii_lowercase();
    if SECRET_KEYS.iter().any(|secret| key.contains(secret)) {
        "[REDACTED]".into()
    } else {
        redact(value, depth)
    }
}

/// Error details as they may be echoed: no secrets, bounded depth and size.
pub fn redact(value: &Value, depth: u32) -> Value {
    if depth > 6 {
        return "[MaxDepth]".into();
    }
    match value {
        Value::String(text) if nerve_compat::utf16::len(text) > 1000 => {
            format!("{}…", nerve_compat::utf16::slice(text, 0, Some(1000))).into()
        }
        Value::Array(items) => items
            .iter()
            .take(50)
            .map(|item| redact(item, depth + 1))
            .collect(),
        Value::Object(object) => object
            .iter()
            .map(|(key, child)| (key.clone(), redact_entry(key, child, depth + 1)))
            .collect::<Map<_, _>>()
            .into(),
        other => other.clone(),
    }
}

/// The HTTP status of a refusal on `POST /api/protocol/v1`.
pub fn http_status(code: NerveErrorCode) -> u16 {
    use NerveErrorCode as Code;
    match code {
        Code::SessionRequired => 400,
        Code::AuthRequired | Code::AuthInvalid => 401,
        Code::AuthForbidden | Code::PolicyDenied | Code::CapabilityRequired => 403,
        Code::MethodNotFound | Code::ResourceNotFound => 404,
        Code::Conflict => 409,
        Code::DomainValidationFailed => 422,
        Code::RateLimited => 429,
        Code::OperationTimeout => 504,
        Code::ServiceUnavailable | Code::Booting => 503,
        Code::InternalError => 500,
        _ => 400,
    }
}
