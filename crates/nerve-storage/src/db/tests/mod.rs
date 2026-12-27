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

/// A database as the first released core left it: one project and one trust row.
fn released_v1(path: &std::path::Path) -> Connection {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    connection
        .execute_batch(
            "CREATE TABLE schema_migrations (
      version INTEGER PRIMARY KEY, name TEXT NOT NULL, checksum TEXT NOT NULL, applied_at TEXT NOT NULL
    ) STRICT",
        )
        .unwrap();
    connection.execute_batch(MIGRATIONS[0].sql).unwrap();
    record(&connection, 0, "original");
    connection
        .execute_batch(
            "INSERT INTO project VALUES ('p','Project','/project','now','now');
             INSERT INTO trusted_resource VALUES ('trust','subagent_profile','p','/profiles.json','Review','digest','trusted','now','now');",
        )
        .unwrap();
    connection
}

fn record(connection: &Connection, index: usize, applied_at: &str) {
    let step = &MIGRATIONS[index];
    connection
        .execute(
            "INSERT INTO schema_migrations VALUES (?, ?, ?, ?)",
            (step.version, step.name, checksum(step.sql), applied_at),
        )
        .unwrap();
}

fn lines(connection: &Connection, sql: &str) -> Vec<String> {
    connection
        .prepare(sql)
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn schema(connection: &Connection) -> Vec<String> {
    lines(
        connection,
        "SELECT type || ' ' || name || ' ' || tbl_name || ' ' || coalesce(sql, '') FROM sqlite_schema ORDER BY type, name",
    )
}

fn number(connection: &Connection, sql: &str) -> i64 {
    connection.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn an_empty_released_core_becomes_the_fresh_schema_and_keeps_trust() {
    let (directory, path) = temporary();
    let mut upgraded = released_v1(&path);
    let v1 = "SELECT name || checksum || applied_at FROM schema_migrations WHERE version=1";
    let original = lines(&upgraded, v1);
    migrations::migrate(&mut upgraded).unwrap();
    let mut fresh = Connection::open(directory.path().join("fresh.sqlite")).unwrap();
    migrations::migrate(&mut fresh).unwrap();

    assert_eq!(schema(&upgraded), schema(&fresh));
    assert_eq!(lines(&upgraded, v1), original);
    assert_eq!(
        lines(
            &upgraded,
            "SELECT name FROM pragma_table_info('conversation_reference')"
        ),
        [
            "conversation_id",
            "provider",
            "resource_key",
            "kind",
            "relationship",
            "source_event_id",
            "created_at"
        ]
    );
    assert_eq!(
        lines(
            &upgraded,
            "SELECT concat_ws('|', id, kind, project_id, resource_key, name, content_digest, status, coalesce(grants, 'null'), created_at, updated_at) FROM trusted_resource"
        ),
        ["trust|agent_profile|p|/profiles.json|Review|sha256:digest|trusted|null|now|now"]
    );
    assert_eq!(number(&upgraded, "PRAGMA foreign_keys"), 1);
    migrations::migrate(&mut upgraded).unwrap();
    upgraded
        .execute_batch("DELETE FROM project WHERE id='p'")
        .unwrap();
    assert_eq!(
        number(&upgraded, "SELECT count(*) FROM trusted_resource"),
        0
    );
}

#[test]
fn a_populated_core_is_left_alone_even_with_custom_schema() {
    let (_directory, path) = temporary();
    let mut connection = released_v1(&path);
    connection
        .execute_batch(
            "INSERT INTO conversation (id,project_id,title,status,status_event_sequence,paused,next_input_sequence,created_at,updated_at)
               VALUES ('c','p','Conversation','idle',0,0,1,'now','now');
             INSERT INTO conversation_config VALUES ('c','{\"provider\":\"test\",\"modelId\":\"model\"}','high','system','instructions','planning','planning','/project');
             CREATE INDEX custom_config_mode ON conversation_config(mode);
             CREATE TABLE audit (value TEXT) STRICT;
             CREATE TRIGGER config_audit AFTER UPDATE OF mode ON conversation_config BEGIN INSERT INTO audit VALUES (NEW.mode); END;
             CREATE VIEW profile_view AS SELECT mode FROM conversation_config;",
        )
        .unwrap();
    let before = schema(&connection);
    let error = migrations::migrate(&mut connection).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Home migration 0002 must verify agent exports")
    );
    assert_eq!(schema(&connection), before);
    assert_eq!(
        number(&connection, "SELECT count(*) FROM schema_migrations"),
        1
    );
    assert_eq!(number(&connection, "PRAGMA foreign_keys"), 1);
}

#[test]
fn a_failed_upgrade_rolls_back_and_restores_enforcement() {
    let (_directory, path) = temporary();
    let mut connection = released_v1(&path);
    connection
        .execute_batch("UPDATE schema_migrations SET checksum='tampered'")
        .unwrap();
    let error = migrations::migrate(&mut connection).unwrap_err();
    assert!(
        error.to_string().contains("checksum mismatch: 1"),
        "{error}"
    );
    assert_eq!(number(&connection, "PRAGMA foreign_keys"), 1);

    connection
        .execute(
            "UPDATE schema_migrations SET checksum=?",
            [checksum(MIGRATIONS[0].sql)],
        )
        .unwrap();
    connection
        .execute_batch(
            "PRAGMA foreign_keys=OFF; UPDATE trusted_resource SET project_id='missing'; PRAGMA foreign_keys=ON",
        )
        .unwrap();
    let before = schema(&connection);
    let error = migrations::migrate(&mut connection).unwrap_err();
    assert!(
        error.to_string().contains("foreign key check failed"),
        "{error}"
    );
    assert_eq!(schema(&connection), before);
    assert_eq!(
        lines(&connection, "SELECT kind FROM trusted_resource"),
        ["subagent_profile"]
    );
    assert_eq!(
        number(&connection, "SELECT count(*) FROM schema_migrations"),
        1
    );
    assert_eq!(number(&connection, "PRAGMA foreign_keys"), 1);
}

#[test]
fn version_3_removes_command_preparation_and_keeps_queued_prompts() {
    let (directory, path) = temporary();
    let mut fresh = Connection::open(directory.path().join("fresh.sqlite")).unwrap();
    migrations::migrate(&mut fresh).unwrap();
    let columns = "SELECT name FROM pragma_table_info('input_queue')";
    assert_eq!(
        number(&fresh, "SELECT max(version) FROM schema_migrations"),
        MIGRATIONS.len() as i64
    );
    let released = lines(&fresh, columns);
    assert!(
        !released
            .iter()
            .any(|c| c == "command_preparation" || c == "prepared_text")
    );

    // A version 2 database: the columns are there and version 3 is not recorded.
    let mut upgraded = Connection::open(&path).unwrap();
    migrations::migrate(&mut upgraded).unwrap();
    upgraded
        .execute_batch(
            "ALTER TABLE input_queue ADD COLUMN command_preparation TEXT CHECK(command_preparation IS NULL OR json_valid(command_preparation));
             ALTER TABLE input_queue ADD COLUMN prepared_text TEXT;
             DELETE FROM schema_migrations WHERE version=3;
             INSERT INTO project VALUES ('p','Project','/project','now','now');",
        )
        .unwrap();
    let required = lines(
        &upgraded,
        "SELECT name FROM pragma_table_info('conversation') WHERE \"notnull\"=1 AND dflt_value IS NULL",
    );
    let value = |name: &str| match name {
        "id" => "c",
        "project_id" => "p",
        "title" => "Conversation",
        "status" => "idle",
        "status_event_sequence" | "paused" => "0",
        "next_input_sequence" => "2",
        "created_at" | "updated_at" => "now",
        "model" => r#"{"provider":"test","modelId":"model"}"#,
        "reasoning_level" => "off",
        "permission_rule_set_id" => "baseline",
        "agent_profile" => "coding",
        "working_directory" => "/project",
        _ => "x",
    };
    upgraded
        .execute(
            &format!(
                "INSERT INTO conversation ({}) VALUES ({})",
                required.join(","),
                vec!["?"; required.len()].join(",")
            ),
            rusqlite::params_from_iter(required.iter().map(|name| value(name))),
        )
        .unwrap();
    upgraded
        .execute_batch(
            "INSERT INTO input_queue
             (input_id,conversation_id,acceptance_sequence,source,content,delivery_target,command_preparation,prepared_text,wake_when_idle,accepted_at)
             VALUES ('i','c',1,'user','\"hello\"','next_turn','{\"blocks\":[]}','prepared',1,'now')",
        )
        .unwrap();
    migrations::migrate(&mut upgraded).unwrap();
    assert_eq!(lines(&upgraded, columns), released);
    assert_eq!(
        lines(&upgraded, "SELECT content FROM input_queue"),
        ["\"hello\""]
    );
    assert!(
        !upgraded
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .exists([])
            .unwrap()
    );
    upgraded
        .execute_batch("UPDATE schema_migrations SET checksum='x' WHERE version=3")
        .unwrap();
    let error = migrations::migrate(&mut upgraded).unwrap_err();
    assert!(
        error.to_string().contains("checksum mismatch: 3"),
        "{error}"
    );
}

#[test]
fn the_trust_rebuild_prefixes_digests_drops_skills_and_frees_the_kinds() {
    let (_directory, path) = temporary();
    let mut connection = released_v1(&path);
    connection
        .execute_batch("DELETE FROM trusted_resource; PRAGMA foreign_keys=OFF")
        .unwrap();
    // As released with 0.41.1: versions 1 to 3.
    for (index, step) in MIGRATIONS.iter().enumerate().take(3).skip(1) {
        connection.execute_batch(step.sql).unwrap();
        record(&connection, index, "then");
    }
    connection.execute_batch("PRAGMA foreign_keys=ON").unwrap();
    let raw = "a".repeat(64);
    let prefixed = format!("sha256:{raw}");
    for (id, kind, project, resource, name, digest) in [
        ("1", "prompt_suggestion", None, "/s.md", Some("s"), &raw),
        (
            "2",
            "project_permissions",
            Some("p"),
            "/perm",
            None,
            &prefixed,
        ),
        ("3", "project_capabilities", Some("p"), "/agent", None, &raw),
        ("4", "agent_profile", Some("p"), "/prof", Some("prof"), &raw),
        ("5", "skill", Some("p"), "/skill", Some("skill"), &raw),
    ] {
        connection
            .execute(
                "INSERT INTO trusted_resource VALUES (?, ?, ?, ?, ?, ?, 'trusted', 'now', 'now')",
                (id, kind, project, resource, name, digest),
            )
            .unwrap();
    }
    migrations::migrate(&mut connection).unwrap();
    assert_eq!(
        lines(
            &connection,
            "SELECT id || ' ' || content_digest || ' ' || coalesce(grants, 'null') FROM trusted_resource ORDER BY id"
        ),
        ["1", "2", "3", "4"].map(|id| format!("{id} {prefixed} null"))
    );
    assert!(
        connection
            .execute_batch("UPDATE trusted_resource SET grants='{'")
            .is_err()
    );
    assert!(
        connection
            .execute_batch("UPDATE trusted_resource SET status='x'")
            .is_err()
    );
    // A new kind needs no rebuild.
    connection
        .execute_batch("UPDATE trusted_resource SET kind='future' WHERE id='1'")
        .unwrap();
}

#[test]
fn the_failure_of_a_job_wins_over_a_failing_rollback() {
    let (_directory, path) = temporary();
    let db = Db::open(&path, fatal().0).unwrap();
    let failed: Result<(), DbError> = db.blocking_call(|session| {
        session.transaction(|session| {
            session.conn().execute_batch("COMMIT")?;
            Err(DbError::Schema("boom".into()))
        })
    });
    assert_eq!(failed.unwrap_err().to_string(), "boom");
    db.close();
}
