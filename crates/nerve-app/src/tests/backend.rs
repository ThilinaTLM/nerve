use nerve_client::contracts::ServerLifecycleProgress;

use super::*;

fn lifecycle(state: ServerLifecycleState) -> ServerLifecycle {
    ServerLifecycle {
        state,
        version: nerve_client::VERSION.into(),
        started_at: String::new(),
        message: "Upgrading local storage".into(),
        progress: None,
        failure: None,
    }
}

fn health(
    owned: Option<&DaemonState>,
    connection: &Connection,
    lifecycle: Option<&ServerLifecycle>,
    ever_connected: bool,
) -> Health {
    Health::of(Inputs {
        owned,
        connection,
        lifecycle,
        ever_connected,
    })
}

#[test]
fn supervisor_failures_and_restarts_win_over_the_connection() {
    let failed = DaemonState::Failed {
        reason: "gave up".into(),
        crash_report: Some("/home/crashes/a.json".into()),
    };
    assert_eq!(
        health(Some(&failed), &Connection::Connected, None, true),
        Health::Failed {
            reason: "gave up".into(),
            report: Some("/home/crashes/a.json".into()),
        }
    );
    let restarting = DaemonState::Restarting {
        attempt: 2,
        reason: "exited".into(),
    };
    assert!(matches!(
        health(Some(&restarting), &Connection::Connecting, None, true),
        Health::Restarting { attempt: 2, .. }
    ));
}

#[test]
fn connected_is_ready() {
    assert!(
        health(
            Some(&DaemonState::Running),
            &Connection::Connected,
            None,
            true
        )
        .is_ready()
    );
    assert!(health(None, &Connection::Connected, None, false).is_ready());
}

#[test]
fn before_the_first_connection_it_is_starting() {
    let connecting = Connection::Disconnected("no daemon.json".into());
    assert_eq!(
        health(Some(&DaemonState::Starting), &connecting, None, false),
        Health::Starting {
            detail: "Starting the Nerve daemon".into()
        }
    );
    assert_eq!(
        health(None, &connecting, None, false),
        Health::Starting {
            detail: "Waiting for the Nerve daemon".into()
        }
    );
}

#[test]
fn upgrades_show_progress() {
    let mut upgrading = lifecycle(ServerLifecycleState::Upgrading);
    upgrading.progress = Some(ServerLifecycleProgress {
        step: "0001-a".into(),
        label: "Importing conversations".into(),
        done: Some(1500.),
        total: Some(2000.),
    });
    assert_eq!(
        health(
            Some(&DaemonState::Running),
            &Connection::Connecting,
            Some(&upgrading),
            false
        ),
        Health::Upgrading {
            detail: "Importing conversations · 1,500 of 2,000".into(),
            progress: Some(0.75),
        }
    );
}

#[test]
fn a_daemon_of_another_version_is_named_before_what_it_is_doing() {
    let mut other = lifecycle(ServerLifecycleState::Failed);
    other.version = "0.0.1".into();
    assert_eq!(
        health(None, &Connection::Connecting, Some(&other), true),
        Health::WrongVersion {
            server: "0.0.1".into()
        }
    );
}

#[test]
fn a_lost_connection_after_connecting_is_reconnecting() {
    assert_eq!(
        health(
            Some(&DaemonState::Running),
            &Connection::Disconnected("connection reset".into()),
            None,
            true
        ),
        Health::Reconnecting {
            detail: "connection reset".into()
        }
    );
}

#[test]
fn a_refused_device_is_signed_out_rather_than_reconnecting() {
    let signed_out = Connection::SignedOut("rejected".into());
    let lifecycle = lifecycle(ServerLifecycleState::Ready);
    assert_eq!(
        health(None, &signed_out, Some(&lifecycle), true),
        Health::SignedOut {
            reason: "rejected".into()
        }
    );
}
