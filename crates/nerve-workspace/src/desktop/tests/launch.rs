//! Unix only: it reads session ids.
#![cfg(unix)]

use super::*;

#[cfg(unix)]
#[tokio::test]
async fn launches_in_a_new_session_and_reports_a_missing_program() {
    let directory = tempfile::tempdir().expect("temp");
    let output = directory.path().join("session");
    let mut command = Command::new("sh");
    command.args([
        "-c",
        "ps -o sid= -p $$ > \"$0.tmp\" && mv \"$0.tmp\" \"$0\"",
    ]);
    command.arg(&output);
    launch_detached(command, true).expect("launch");
    let session = loop {
        if let Ok(text) = std::fs::read_to_string(&output) {
            break text;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    // SAFETY: getsid only reads kernel state.
    let own = unsafe { libc::getsid(0) };
    assert_ne!(session.trim(), own.to_string());
    let missing = launch_detached(Command::new("nerve-no-such-program"), true);
    assert_eq!(
        missing.map_err(|error| error.kind()),
        Err(std::io::ErrorKind::NotFound)
    );
}
