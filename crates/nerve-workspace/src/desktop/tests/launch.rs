//! Unix only: it reads process group ids.
#![cfg(unix)]

use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launches_in_a_new_session_and_reports_a_missing_program() {
    let directory = tempfile::tempdir().expect("temp");
    let output = directory.path().join("session");
    let mut command = Command::new("sh");
    // The leader of a new session leads its process group too, and every `ps` can show that.
    command.args([
        "-c",
        "echo $$ $(ps -o pgid= -p $$) > \"$0.tmp\" && mv \"$0.tmp\" \"$0\"",
    ]);
    command.arg(&output);
    launch_detached(command, true).expect("launch");
    let ids = tokio::time::timeout(std::time::Duration::from_secs(30), async {
        loop {
            if let Ok(text) = std::fs::read_to_string(&output) {
                break text;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the program ran");
    let ids: Vec<&str> = ids.split_whitespace().collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert_eq!(ids[0], ids[1]);
    let missing = launch_detached(Command::new("nerve-no-such-program"), true);
    assert_eq!(
        missing.map_err(|error| error.kind()),
        Err(std::io::ErrorKind::NotFound)
    );
}
