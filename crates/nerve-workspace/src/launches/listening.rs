//! The TCP ports of running launches, and taking over a port for a definition.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use nerve_contracts::{LaunchListeningPort, LaunchPortConflictListener, LaunchRuntime};
use nerve_process::process::TcpListenerInfo;
use serde_json::json;

use super::system::{LaunchProcess, LaunchSystem};
use crate::ServiceError;

fn listening_port(listener: &TcpListenerInfo, now: &str) -> Option<LaunchListeningPort> {
    let mut value = json!({
        "protocol": listener.protocol,
        "address": listener.address,
        "port": listener.port,
        "pid": listener.pid,
        "detectedAt": now,
    });
    if let Some(group) = listener.process_group_id {
        value["processGroupId"] = json!(group);
    }
    if let Some(ticks) = listener
        .identity
        .strip_prefix("linux:")
        .and_then(|ticks| ticks.parse::<u64>().ok())
    {
        value["processStartTimeTicks"] = json!(ticks);
    }
    serde_json::from_value(value).ok()
}

/// The listeners of the launch's process group (or of its Windows Job), sorted and
/// without duplicates. A launch whose shell is gone has none.
pub(super) fn runtime_ports(
    system: &dyn LaunchSystem,
    process: &dyn LaunchProcess,
    runtime: &LaunchRuntime,
) -> Result<Vec<LaunchListeningPort>, String> {
    if !system.is_alive(runtime)? {
        return Ok(Vec::new());
    }
    let members = match runtime.process_group_id {
        Some(_) => Vec::new(),
        None => process.process_ids()?,
    };
    let now = super::logs::now_iso();
    let mut seen = HashSet::new();
    let mut ports: Vec<_> = system
        .listeners(None)?
        .iter()
        .filter(|listener| match runtime.process_group_id {
            Some(group) => listener.process_group_id.map(u64::from) == Some(group),
            None => members.contains(&listener.pid),
        })
        .filter_map(|listener| listening_port(listener, &now))
        .filter(|port| {
            seen.insert((
                port.protocol.as_str(),
                port.address.clone(),
                port.port,
                port.pid,
                port.process_start_time_ticks,
            ))
        })
        .collect();
    ports.sort_by(|a, b| {
        (a.port, a.protocol.as_str(), &a.address, a.pid.unwrap_or(0)).cmp(&(
            b.port,
            b.protocol.as_str(),
            &b.address,
            b.pid.unwrap_or(0),
        ))
    });
    Ok(ports)
}

type Listeners = Vec<(LaunchPortConflictListener, TcpListenerInfo)>;

fn inspect(system: &dyn LaunchSystem, port: u16) -> Result<Listeners, ServiceError> {
    let listeners = system
        .listeners(Some(port))
        .map_err(ServiceError::internal)?;
    Ok(listeners
        .into_iter()
        .filter_map(|listener| {
            let mut value = json!({
                "protocol": listener.protocol,
                "address": listener.address,
                "port": listener.port,
                "pid": listener.pid,
                "identity": listener.identity,
            });
            if let Some(name) = &listener.process_name {
                value["processName"] = json!(name);
            }
            serde_json::from_value(value)
                .ok()
                .map(|conflict| (conflict, listener))
        })
        .collect())
}

fn key(listener: &LaunchPortConflictListener) -> (u64, &str) {
    (listener.pid, &listener.identity)
}

/// Returns the listeners that still hold the port. With `approved`, the approved
/// processes are stopped first; a listener the user did not approve stops the takeover.
pub(super) async fn free_port(
    system: &dyn LaunchSystem,
    port: u16,
    approved: Option<&[LaunchPortConflictListener]>,
) -> Result<Vec<LaunchPortConflictListener>, ServiceError> {
    let mut current = inspect(system, port)?;
    let Some(approved) = approved else {
        return Ok(conflicts(current));
    };
    let approved: HashSet<_> = approved.iter().map(key).collect();
    for signal in ["SIGTERM", "SIGKILL"] {
        if current.is_empty()
            || current
                .iter()
                .any(|(listener, _)| !approved.contains(&key(listener)))
        {
            break;
        }
        let unique: HashMap<_, _> = current
            .iter()
            .map(|(conflict, listener)| (key(conflict), listener))
            .collect();
        for listener in unique.values() {
            system
                .terminate_listener(listener, signal)
                .map_err(ServiceError::internal)?;
        }
        for _ in 0..15 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            current = inspect(system, port)?;
            if current.is_empty() {
                return Ok(Vec::new());
            }
        }
        current = inspect(system, port)?;
    }
    Ok(conflicts(current))
}

fn conflicts(listeners: Listeners) -> Vec<LaunchPortConflictListener> {
    listeners
        .into_iter()
        .map(|(conflict, _)| conflict)
        .collect()
}

#[cfg(test)]
#[path = "tests/listening.rs"]
mod tests;
