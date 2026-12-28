#[cfg(target_os = "linux")]
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;

use super::*;
#[cfg(target_os = "linux")]
use crate::launches::system::NativeLaunchSystem;
use crate::launches::system::{LaunchProcess, SpawnRequest, SpawnedLaunch};

struct Listening(Vec<TcpListenerInfo>);

struct Members(Vec<u32>);

impl LaunchProcess for Members {
    fn terminate(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn process_ids(&self) -> Result<Vec<u32>, String> {
        Ok(self.0.clone())
    }
}

#[async_trait]
impl LaunchSystem for Listening {
    async fn spawn(&self, _request: SpawnRequest) -> Result<SpawnedLaunch, ServiceError> {
        Err(ServiceError::internal("not spawned here"))
    }

    fn is_alive(&self, runtime: &LaunchRuntime) -> Result<bool, String> {
        Ok(runtime.child_pid != 0)
    }

    fn listeners(&self, _port: Option<u16>) -> Result<Vec<TcpListenerInfo>, String> {
        Ok(self.0.clone())
    }

    fn terminate_listener(&self, _: &TcpListenerInfo, _: &str) -> Result<(), String> {
        Err("stopping is refused".to_owned())
    }
}

fn listener(port: u16, pid: u32, group: u32) -> TcpListenerInfo {
    TcpListenerInfo {
        protocol: "tcp",
        address: "127.0.0.1".to_owned(),
        port,
        pid,
        process_group_id: Some(group),
        identity: "linux:7".to_owned(),
        process_name: None,
    }
}

fn runtime(pid: u32) -> LaunchRuntime {
    serde_json::from_value(json!({
        "version": 2, "platform": "linux", "childPid": pid, "processGroupId": 42,
        "detached": true, "shell": true, "containment": "process-group",
        "spawnedAt": "2026-01-01T00:00:00.000Z",
        "identity": { "kind": "linux", "startTimeTicks": 1 },
        "capabilities": { "identity": true, "processTree": true, "listeningPorts": true },
    }))
    .expect("runtime")
}

#[test]
fn a_launch_owns_the_ports_of_its_group_sorted_and_once() {
    let system = Listening(vec![
        listener(5000, 43, 42),
        listener(3000, 44, 42),
        listener(3000, 44, 42),
        listener(4000, 45, 99),
    ]);
    let none = Members(Vec::new());
    let ports = runtime_ports(&system, &none, &runtime(42)).expect("ports");
    let found: Vec<u64> = ports.iter().map(|port| port.port).collect();
    assert_eq!(found, [3000, 5000]);
    assert_eq!(ports[0].process_start_time_ticks, Some(7));
    assert!(
        runtime_ports(&system, &none, &runtime(0))
            .expect("gone")
            .is_empty()
    );
}

#[test]
fn without_a_group_a_launch_owns_the_ports_of_its_processes() {
    let system = Listening(vec![listener(3000, 44, 0), listener(4000, 45, 0)]);
    let mut runtime = runtime(42);
    runtime.process_group_id = None;
    let ports = runtime_ports(&system, &Members(vec![42, 44]), &runtime).expect("ports");
    let found: Vec<u64> = ports.iter().map(|port| port.port).collect();
    assert_eq!(found, [3000]);
}

#[tokio::test]
async fn a_listener_the_user_did_not_approve_is_left_alone() {
    let system = Listening(vec![listener(3000, 44, 42)]);
    let conflicts = free_port(&system, 3000, None).await.expect("inspected");
    assert_eq!(conflicts.len(), 1);
    let mut other = conflicts[0].clone();
    other.identity = "linux:8".to_owned();
    // Stopping would fail, so a result shows that nothing was stopped.
    let left = free_port(&system, 3000, Some(&[other]))
        .await
        .expect("kept");
    assert_eq!(left, conflicts);
}

#[cfg(target_os = "linux")]
#[test]
fn the_listeners_of_this_process_are_seen() {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").expect("bound");
    let port = socket.local_addr().expect("address").port();
    let system = NativeLaunchSystem::new(Arc::new(|| None));
    let listeners = system.listeners(Some(port)).expect("listeners");
    let mine = listeners.iter().find(|l| l.pid == std::process::id());
    let mine = mine.expect("this process");
    assert_eq!(mine.port, port);
    assert!(!mine.identity.is_empty());
}
