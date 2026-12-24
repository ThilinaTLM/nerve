use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;
use serde_json::Value;

use super::*;

fn fatal() -> (FatalHandler, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    let handler: FatalHandler = Arc::new(move |message: &str| {
        record.lock().unwrap().push(message.to_owned());
    });
    (handler, seen)
}

fn temporary() -> (tempfile::TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("nerve.sqlite");
    (directory, path)
}

fn count(db: &Db) -> i64 {
    db.blocking_call(|session| {
        session
            .conn()
            .query_row("SELECT count(*) FROM project", [], |row| row.get(0))
            .map_err(DbError::from)
    })
    .unwrap()
}

/// For async tests, which cannot use `blocking_call`.
fn count_in(path: &std::path::Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT count(*) FROM project", [], |row| row.get(0))
        .unwrap()
}

fn insert(session: &mut Session, id: &str) -> Result<(), DbError> {
    session.conn().execute(
        "INSERT INTO project VALUES (?, 'name', '/directory', 'now', 'now')",
        [id],
    )?;
    Ok(())
}

#[test]
fn a_new_database_has_the_released_schema_and_checksums() {
    let (_directory, path) = temporary();
    Db::open(&path, fatal().0).unwrap().close();
    // Reopening verifies the recorded checksums.
    Db::open(&path, fatal().0).unwrap().close();
    let connection = Connection::open(&path).unwrap();

    let applied: Vec<String> = connection
        .prepare("SELECT version || ':' || checksum FROM schema_migrations ORDER BY version")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(
        applied,
        [
            "1:2342e3fd7f060d11b8ab99fea3d6f1cf608ce4c2b608ca9763b3a7028946d03c",
            "2:981181bd6d2cf9fd5fc32c2a36b0278a1cea7c590fba592bb7a8b02c28db4d7b",
            "3:f4a5ff01b088046ec3a209592b27daebfb385eecfee80b23232cbcf29e6c22ec",
            "4:701db0980c4f78dc6f61ed4c42c1041824d1604fb9b25d5be27f3f5eedef9ebf",
            "5:bd99584b4a9a581aab83ddb3c53563e913b68cc89cba0709b8ace4dcb7d26bc0",
        ]
    );
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");

    // `sqlite_master` of a fresh database made by the reference server.
    let expected: Vec<Value> =
        serde_json::from_str(include_str!("../../../tests/fixtures/core-schema.json")).unwrap();
    let actual: Vec<Value> = connection
        .prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")
        .unwrap()
        .query_map([], |row| {
            Ok(serde_json::json!({
                "type": row.get::<_, String>(0)?,
                "name": row.get::<_, String>(1)?,
                "tbl_name": row.get::<_, String>(2)?,
                "sql": row.get::<_, Option<String>>(3)?,
            }))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn unknown_and_changed_migrations_are_refused() {
    let (_directory, path) = temporary();
    Db::open(&path, fatal().0).unwrap().close();
    let change = |sql: &str| {
        Connection::open(&path).unwrap().execute_batch(sql).unwrap();
        Db::open(&path, fatal().0).err().unwrap().to_string()
    };

    assert_eq!(
        change("UPDATE schema_migrations SET checksum='x' WHERE version=3"),
        "Core migration checksum mismatch: 3"
    );
    assert_eq!(
        change("UPDATE schema_migrations SET version=9 WHERE version=3"),
        "Unsupported core schema version: 9"
    );
}

#[test]
fn version_2_refuses_conversations_that_were_not_exported() {
    let (_directory, path) = temporary();
    let connection = Connection::open(&path).unwrap();
    connection.execute_batch(MIGRATIONS[0].sql).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, name TEXT NOT NULL, checksum TEXT NOT NULL, applied_at TEXT NOT NULL) STRICT;
             PRAGMA foreign_keys=OFF;
             INSERT INTO conversation_config DEFAULT VALUES;",
        )
        .or_else(|_| {
            // The table has required columns: fill them by name.
            let columns: Vec<String> = connection
                .prepare("SELECT name FROM pragma_table_info('conversation_config')")?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let values = vec!["'1'"; columns.len()].join(",");
            connection.execute_batch(&format!(
                "PRAGMA ignore_check_constraints=ON; INSERT INTO conversation_config VALUES ({values});"
            ))
        })
        .unwrap();
    connection
        .execute(
            "INSERT INTO schema_migrations VALUES (1, 'conversation core foundation', ?, 'then')",
            [checksum(MIGRATIONS[0].sql)],
        )
        .unwrap();
    drop(connection);

    assert_eq!(
        Db::open(&path, fatal().0).err().unwrap().to_string(),
        "Home migration 0002 must verify agent exports before core SQL v2"
    );
}

#[tokio::test]
async fn jobs_run_in_call_order_even_when_nobody_waits() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let mut last = None;
    for number in 0..100 {
        let order = Arc::clone(&order);
        last = Some(db.call(move |_| {
            order.lock().unwrap().push(number);
            Ok::<_, DbError>(())
        }));
    }
    last.unwrap().await.unwrap();
    assert_eq!(*order.lock().unwrap(), (0..100).collect::<Vec<_>>());
}

#[test]
fn nested_transactions_join_and_hooks_wait_for_the_outer_commit() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let events = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&events);
    let note = move |text: &'static str| {
        let log = Arc::clone(&log);
        move || log.lock().unwrap().push(text)
    };

    let failed: Result<(), DbError> = db.blocking_call({
        let note = note.clone();
        move |session| {
            session.transaction(|outer| {
                outer.transaction(|inner| {
                    inner.after_commit(note("dropped"));
                    insert(inner, "a")
                })?;
                Err(DbError::Schema("no".into()))
            })
        }
    });
    assert!(failed.is_err());
    assert_eq!(count(&db), 0);

    db.blocking_call(move |session| {
        session.after_commit(note("outside"));
        let seen = note.clone();
        session.transaction(|outer| {
            outer.after_commit(seen("first"));
            outer.transaction(|inner| {
                inner.after_commit(seen("second"));
                insert(inner, "a")
            })?;
            outer.after_commit(seen("third"));
            Ok::<_, DbError>(())
        })?;
        session.after_commit(note("after"));
        Ok::<_, DbError>(())
    })
    .unwrap();

    assert_eq!(
        *events.lock().unwrap(),
        ["outside", "first", "second", "third", "after"]
    );
    assert_eq!(count(&db), 1);
}

#[test]
fn a_transaction_a_job_left_open_is_rolled_back() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    db.blocking_call(|session| {
        session.conn().execute_batch("BEGIN")?;
        insert(session, "a")
    })
    .unwrap();
    assert_eq!(count(&db), 0);

    // The original error wins when the work committed by itself.
    let error: DbError = db
        .blocking_call(|session| {
            session.transaction(|tx| {
                tx.conn().execute_batch("COMMIT")?;
                Err::<(), _>(DbError::Schema("boom".into()))
            })
        })
        .unwrap_err();
    assert_eq!(error.to_string(), "boom");
}

#[test]
fn a_panic_in_a_plain_job_fails_only_that_job() {
    let (_directory, path) = temporary();
    let (handler, seen) = fatal();
    let db = Db::open(&path, handler).unwrap();

    let result: Result<(), DbError> = db.blocking_call(|session| {
        session.transaction(|tx| {
            insert(tx, "a")?;
            panic!("broken job")
        })
    });

    assert!(matches!(result, Err(DbError::Panicked(message)) if message == "broken job"));
    assert_eq!(count(&db), 0);
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_panic_in_a_critical_job_stops_the_database() {
    let (_directory, path) = temporary();
    let (handler, seen) = fatal();
    let db = Db::open(&path, handler).unwrap();
    let ran = Arc::new(AtomicUsize::new(0));

    let broken = db.call_critical(|session| {
        session.transaction(|tx| {
            insert(tx, "a")?;
            panic!("engine bug")
        })
    });
    let counted = Arc::clone(&ran);
    let queued = db.call(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok::<_, DbError>(())
    });

    let broken: Result<(), DbError> = broken.await;
    assert!(matches!(broken, Err(DbError::Panicked(_))));
    assert!(matches!(queued.await, Err(DbError::Failed)));
    assert!(matches!(
        db.call(|_| Ok::<_, DbError>(())).await,
        Err(DbError::Failed)
    ));
    assert_eq!(ran.load(Ordering::SeqCst), 0);
    assert_eq!(*seen.lock().unwrap(), ["engine bug"]);
    db.close();
    assert_eq!(count_in(&path), 0);
}

#[test]
fn a_panicking_commit_hook_stops_the_database_for_any_job() {
    let (_directory, path) = temporary();
    let (handler, seen) = fatal();
    let db = Db::open(&path, handler).unwrap();

    let result: Result<(), DbError> = db.blocking_call(|session| {
        session.transaction(|tx| {
            tx.after_commit(|| panic!("memory"));
            insert(tx, "a")
        })
    });

    assert!(matches!(result, Err(DbError::Panicked(_))));
    assert_eq!(seen.lock().unwrap().len(), 1);
    assert!(matches!(
        db.blocking_call(|_| Ok::<_, DbError>(())),
        Err(DbError::Failed)
    ));
}

#[tokio::test]
async fn close_runs_queued_jobs_and_refuses_later_ones() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let queued = db.call(|session| insert(session, "a"));
    db.close();
    queued.await.unwrap();
    assert!(matches!(
        db.call(|_| Ok::<_, DbError>(())).await,
        Err(DbError::Closed)
    ));
    assert_eq!(count_in(&path), 1);
}

#[test]
#[cfg_attr(debug_assertions, should_panic(expected = "another database job"))]
fn a_job_cannot_wait_for_another_job() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let inner = db.clone();
    let result: Result<(), DbError> =
        db.blocking_call(move |_| inner.blocking_call(|_| Ok::<_, DbError>(())));
    // Debug builds fail the job with the assertion; release builds return the error.
    match result {
        Err(DbError::Panicked(message)) => panic!("{message}"),
        other => assert!(matches!(other, Err(DbError::Reentrant))),
    }
}

#[test]
fn misspelled_columns_are_not_read_as_strings() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let result: Result<i64, DbError> = db.blocking_call(|session| {
        Ok(session
            .conn()
            .query_row("SELECT count(\"nme\") FROM project", [], |row| row.get(0))?)
    });
    assert!(result.is_err());
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_gate_runs_jobs_in_the_order_the_test_chooses() {
    let (_directory, path) = temporary();
    let (handler, seen) = fatal();
    let (db, gate) = Db::open_gated(&path, handler).unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let job = |name: &'static str| {
        let order = Arc::clone(&order);
        move |_: &mut Session| {
            order.lock().unwrap().push(name);
            Ok::<_, DbError>(name)
        }
    };

    let first = db.call(job("first"));
    let second = db.call_critical(job("second"));
    let pending = gate.pending();
    assert_eq!(
        pending.iter().map(|job| job.kind).collect::<Vec<_>>(),
        [JobKind::Call, JobKind::Critical]
    );
    assert!(order.lock().unwrap().is_empty());

    assert!(gate.release(pending[1].id));
    assert!(gate.release(pending[0].id));
    assert!(!gate.release(pending[0].id));
    assert_eq!(first.await.unwrap(), "first");
    assert_eq!(second.await.unwrap(), "second");
    assert_eq!(*order.lock().unwrap(), ["second", "first"]);
    assert_eq!(db.blocking_call(job("now")).unwrap(), "now");

    // A kill: parked jobs never run.
    let parked = db.call(|session| insert(session, "a"));
    drop(gate);
    assert!(matches!(parked.await, Err(DbError::Closed)));
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(count_in(&path), 0);
}

#[tokio::test]
async fn a_job_may_drop_the_last_handle() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let held = db.clone();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let result = db.call(move |session| {
        released.recv().unwrap();
        drop(held);
        insert(session, "a")
    });
    drop(db);
    release.send(()).unwrap();
    result.await.unwrap();
}
