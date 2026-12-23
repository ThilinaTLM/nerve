use nerve_client::{LifecycleFailure, LifecycleProgress};

use super::*;

fn lifecycle(state: LifecycleState) -> Lifecycle {
    Lifecycle {
        state,
        message: "Upgrading local storage".into(),
        progress: None,
        failure: None,
    }
}

fn health(
    owned: Option<&DaemonState>,
    connection: &Connection,
    lifecycle: Option<&Lifecycle>,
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
            retry: Some(Retry::RestartDaemon),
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
    let mut upgrading = lifecycle(LifecycleState::Upgrading);
    upgrading.progress = Some(LifecycleProgress {
        label: "Importing conversations".into(),
        done: Some(3.),
        total: Some(4.),
    });
    assert_eq!(
        health(
            Some(&DaemonState::Running),
            &Connection::Connecting,
            Some(&upgrading),
            false
        ),
        Health::Upgrading {
            detail: "Importing conversations".into(),
            progress: Some(0.75),
        }
    );
}

#[test]
fn a_failed_startup_offers_retry_only_when_retryable() {
    let mut failed = lifecycle(LifecycleState::Failed);
    failed.failure = Some(LifecycleFailure {
        message: "Migration failed".into(),
        retryable: false,
        report_path: None,
    });
    assert!(matches!(
        health(None, &Connection::Connecting, Some(&failed), false),
        Health::Failed { retry: None, .. }
    ));
    failed.failure.as_mut().unwrap().retryable = true;
    assert!(matches!(
        health(None, &Connection::Connecting, Some(&failed), false),
        Health::Failed {
            retry: Some(Retry::RetryStartup),
            ..
        }
    ));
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
