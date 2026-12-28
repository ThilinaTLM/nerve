use super::*;
use crate::process::RequestedPolicy;

/// Whether PowerShell could allocate 1 GiB.
async fn allocates(pool: Option<&OwnedJob>) -> bool {
    let mut command = Command::new("powershell.exe");
    command.args([
        "-NoProfile",
        "-Command",
        "try { $a = New-Object byte[] 1GB; exit 0 } catch { exit 3 }",
    ]);
    let policy = ResourcePolicy::normalize(RequestedPolicy {
        low_priority: true,
        ..RequestedPolicy::default()
    })
    .unwrap();
    let (mut child, _job, _) = spawn_in_jobs(&mut command, &policy, pool).expect("spawn");
    child.wait().await.unwrap().success()
}

#[tokio::test]
async fn commands_share_the_memory_limit_of_their_parent_job() {
    assert!(allocates(None).await);
    let pool = create_command_pool(512 * 1024 * 1024).unwrap();
    assert!(!allocates(Some(&pool)).await);
}
