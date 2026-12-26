//! `maintenance.*` over the one lane, which `storage.cleanup` made.

use nerve_contracts::operations::{MaintenanceCancel, MaintenanceGet};
use nerve_protocol::ports::{OperationRegistry, Register};
use nerve_workspace::maintenance::Maintenance;
use serde_json::json;

use super::{Registered, failed, shaped};

pub fn register(registry: &mut dyn OperationRegistry, maintenance: &Maintenance) -> Registered {
    let held = maintenance.clone();
    registry.handle::<MaintenanceGet, _, _>(move |_, _| {
        let maintenance = held.clone();
        async move { shaped(json!({ "operation": maintenance.get() })) }
    })?;
    let held = maintenance.clone();
    registry.handle::<MaintenanceCancel, _, _>(move |_, params| {
        let maintenance = held.clone();
        async move {
            let operation = maintenance.cancel(&params.operation_id).map_err(failed)?;
            shaped(json!({ "operation": operation }))
        }
    })?;
    Ok(())
}
