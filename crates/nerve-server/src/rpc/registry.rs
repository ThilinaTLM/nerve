//! One handler per operation. Each area registers its own through
//! [`OperationRegistry`].
//!
//! A call that is not a read runs on its own task from the moment it is
//! accepted, so a client that disconnects never stops a change halfway.

use std::sync::Arc;
use std::time::Instant;

use crate::diagnostics::performance::COLLECTOR;
use futures::FutureExt;
use nerve_contracts::{ApiError, OPERATIONS, OperationKind};
use nerve_protocol::dispatch::Operations;
use nerve_protocol::ports::{Handler, OperationRegistry, RegisterError};
use tokio_util::task::TaskTracker;

#[derive(Default)]
pub struct Registry {
    operations: Operations,
    /// The changes still running; shutdown waits for them.
    running: TaskTracker,
}

impl Registry {
    pub fn new(running: TaskTracker) -> Self {
        Registry {
            operations: Operations::new(),
            running,
        }
    }

    /// Operations nobody registered yet. A finished server has none.
    pub fn missing(&self) -> Vec<&'static str> {
        self.operations.missing()
    }

    /// The table to dispatch from. Unregistered operations answer that they are
    /// not implemented.
    pub fn seal(mut self) -> Result<Arc<Operations>, RegisterError> {
        for method in self.missing() {
            self.operations.add(method, not_implemented(method))?;
        }
        Ok(Arc::new(self.operations))
    }
}

impl OperationRegistry for Registry {
    fn add(&mut self, method: &'static str, handler: Handler) -> Result<(), RegisterError> {
        let read = OPERATIONS
            .iter()
            .any(|spec| spec.method == method && spec.kind == OperationKind::Read);
        let handler = measured(method, handler);
        let handler = if read {
            handler
        } else {
            detached(handler, self.running.clone())
        };
        self.operations.add(method, handler)
    }
}

/// Times a call while performance diagnostics are on.
fn measured(method: &'static str, handler: Handler) -> Handler {
    Arc::new(move |ctx, params| {
        if !COLLECTOR.enabled() {
            return handler(ctx, params);
        }
        let started = Instant::now();
        let call = handler(ctx, params)?;
        Ok(async move {
            let result = call.await;
            if result.is_err() {
                COLLECTOR.count("rpc.error", 1.0, Some(method));
            }
            let milliseconds = started.elapsed().as_secs_f64() * 1000.0;
            COLLECTOR.duration("rpc.handler", milliseconds, Some(method));
            result
        }
        .boxed())
    })
}

fn detached(handler: Handler, running: TaskTracker) -> Handler {
    Arc::new(move |ctx, params| {
        // Spawned now, not when the reply is first awaited.
        let task = running.spawn(handler(ctx, params)?);
        Ok(async move {
            task.await
                .unwrap_or_else(|_| Err(ApiError::internal("Operation failed")))
        }
        .boxed())
    })
}

fn not_implemented(method: &'static str) -> Handler {
    Arc::new(move |_, _| {
        tracing::warn!(method, "a client called an operation without a handler");
        Ok(async move {
            Err(ApiError::new(
                501,
                "NOT_IMPLEMENTED",
                format!("Operation {method} is not implemented yet."),
            ))
        }
        .boxed())
    })
}

#[cfg(test)]
#[path = "tests/registry.rs"]
mod tests;
