//! The released core SQL. Its bytes are hashed into `schema_migrations`, so a released file
//! never changes, and an unknown version or checksum is refused.

use std::time::Instant;

use rusqlite::{Connection, TransactionBehavior};
use sha2::{Digest, Sha256};

use super::DbError;

#[derive(Debug)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

pub const MIGRATIONS: [Migration; 5] = [
    Migration {
        version: 1,
        name: "conversation core foundation",
        sql: include_str!("../../sql/v1.sql"),
    },
    Migration {
        version: 2,
        name: "agent profiles",
        sql: include_str!("../../sql/v2.sql"),
    },
    Migration {
        version: 3,
        name: "remove command preparation",
        sql: include_str!("../../sql/v3.sql"),
    },
    Migration {
        version: 4,
        name: "trust decisions v3",
        sql: include_str!("../../sql/v4.sql"),
    },
    Migration {
        version: 5,
        name: "accounts",
        sql: include_str!("../../sql/v5.sql"),
    },
];

pub fn checksum(sql: &str) -> String {
    Sha256::digest(sql.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn migrate(connection: &mut Connection) -> Result<(), DbError> {
    let foreign_keys: bool = connection.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    // Table rebuilds with `DROP TABLE` must not cascade.
    connection.execute_batch("PRAGMA foreign_keys=OFF")?;
    let result = apply(connection);
    connection.execute_batch(if foreign_keys {
        "PRAGMA foreign_keys=ON"
    } else {
        "PRAGMA foreign_keys=OFF"
    })?;
    result
}

fn apply(connection: &mut Connection) -> Result<(), DbError> {
    // Dropping the transaction without a commit rolls it back.
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
      version INTEGER PRIMARY KEY, name TEXT NOT NULL, checksum TEXT NOT NULL, applied_at TEXT NOT NULL
    ) STRICT",
    )?;
    let applied = transaction
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")?
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    for (version, recorded) in &applied {
        let step = MIGRATIONS
            .iter()
            .find(|step| step.version == *version)
            .ok_or_else(|| {
                DbError::Schema(format!("Unsupported core schema version: {version}"))
            })?;
        if *recorded != checksum(step.sql) {
            return Err(DbError::Schema(format!(
                "Core migration checksum mismatch: {version}"
            )));
        }
    }
    let mut changed = false;
    for step in &MIGRATIONS {
        if applied.iter().any(|(version, _)| *version == step.version) {
            continue;
        }
        changed = true;
        let started = Instant::now();
        if step.version == 2 {
            refuse_unexported_conversations(&transaction)?;
        }
        transaction.execute_batch(step.sql)?;
        transaction.execute(
            "INSERT INTO schema_migrations(version, name, checksum, applied_at) VALUES (?, ?, ?, ?)",
            (step.version, step.name, checksum(step.sql), crate::time::now_iso()),
        )?;
        // A new database is no upgrade.
        if !applied.is_empty() {
            let duration_ms = started.elapsed().as_millis() as u64;
            tracing::info!(
                version = step.version,
                duration_ms,
                "database upgraded: {}",
                step.name
            );
        }
    }
    if changed
        && transaction
            .prepare("PRAGMA foreign_key_check")?
            .exists([])?
    {
        return Err(DbError::Schema(
            "Core migration foreign key check failed".into(),
        ));
    }
    transaction.commit()?;
    Ok(())
}

/// Populated released storage is exclusively exported and dropped by home step 0002. Only
/// empty tables may be rebuilt here.
fn refuse_unexported_conversations(connection: &Connection) -> Result<(), DbError> {
    let populated: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM conversation_config) OR EXISTS(SELECT 1 FROM conversation)",
        [],
        |row| row.get(0),
    )?;
    if populated {
        return Err(DbError::Schema(
            "Home migration 0002 must verify agent exports before core SQL v2".into(),
        ));
    }
    Ok(())
}
