//! Comparison scenario 9 of area 03: a full disk and a read-only home during a write of each
//! durability class. The full disk needs a file system of its own, so it runs on request:
//!
//! `bwrap --dev-bind / / --size 4194304 --tmpfs /mnt env NERVE_SMALL_DIR=/mnt \
//!      cargo test -p nerve-storage --test full_disk -- --ignored`
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use nerve_storage::db::{Db, DbError};
use nerve_storage::files::{
    Durability, WriteOptions, append_json_lines, atomic_write, create_if_missing, set_mode,
};
use nerve_storage::secrets::SecretStore;

const CLASSES: [Durability; 3] = [Durability::None, Durability::File, Durability::Directory];

fn options(durability: Durability) -> WriteOptions {
    WriteOptions {
        mode: Some(0o600),
        durability,
    }
}

fn open_database(path: &Path) -> Result<Db, DbError> {
    Db::open(path, Arc::new(|message: &str| panic!("{message}")))
}

async fn insert(db: &Db, bytes: usize) -> Result<(), DbError> {
    db.call(move |session| {
        let conn = session.conn();
        conn.execute_batch("CREATE TABLE IF NOT EXISTS probe (value BLOB)")?;
        conn.execute("INSERT INTO probe VALUES (zeroblob(?1))", [bytes as i64])?;
        Ok(())
    })
    .await
}

async fn rows(db: &Db) -> (i64, String) {
    db.call(|session| {
        let conn = session.conn();
        let count = conn.query_row("SELECT count(*) FROM probe", [], |row| row.get(0))?;
        let check = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
        Ok::<_, DbError>((count, check))
    })
    .await
    .unwrap()
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// One file of each class, a JSON lines file, a secret store and a database.
struct Written {
    home: PathBuf,
    db: Db,
    secrets: SecretStore,
}

impl Written {
    async fn new(home: PathBuf) -> Written {
        for durability in CLASSES {
            let path = home.join(format!("files/{durability:?}"));
            atomic_write(&path, b"old".to_vec(), options(durability))
                .await
                .unwrap();
        }
        append_json_lines(&home.join("files/lines.jsonl"), &[1], Some(0o600))
            .await
            .unwrap();
        let secrets = SecretStore::new(&home);
        secrets.initialize().await.unwrap();
        secrets.set("name", "old").await.unwrap();
        let db = open_database(&home.join("files/db.sqlite")).unwrap();
        insert(&db, 1).await.unwrap();
        Written { home, db, secrets }
    }

    /// Every write fails and leaves what was there, without temporary files.
    async fn all_fail(&self) {
        let files = self.home.join("files");
        let before = (names(&files), names(&self.home.join("secrets")));
        let big = vec![b'n'; 64 * 1024];
        for durability in CLASSES {
            let path = files.join(format!("{durability:?}"));
            atomic_write(&path, big.clone(), options(durability))
                .await
                .unwrap_err();
            assert_eq!(fs::read(&path).unwrap(), b"old", "{durability:?}");
        }
        create_if_missing(&files.join("new"), big, Some(0o600))
            .await
            .unwrap_err();
        let lines = files.join("lines.jsonl");
        append_json_lines(&lines, &["n".repeat(64 * 1024)], Some(0o600))
            .await
            .unwrap_err();
        assert!(fs::read(&lines).unwrap().starts_with(b"1\n"));
        self.secrets
            .set("name", &"n".repeat(64 * 1024))
            .await
            .unwrap_err();
        assert_eq!(
            self.secrets.get("name").await.unwrap().as_deref(),
            Some("old")
        );
        assert_eq!(before, (names(&files), names(&self.home.join("secrets"))));
    }

    /// The same process writes again once there is room.
    async fn all_succeed(&self) {
        for durability in CLASSES {
            let path = self.home.join(format!("files/{durability:?}"));
            atomic_write(&path, b"new".to_vec(), options(durability))
                .await
                .unwrap();
        }
        self.secrets.set("name", "new").await.unwrap();
        let (before, _) = rows(&self.db).await;
        insert(&self.db, 1).await.unwrap();
        assert_eq!(rows(&self.db).await, (before + 1, "ok".to_owned()));
    }
}

#[tokio::test]
#[ignore = "needs NERVE_SMALL_DIR, a small file system of its own"]
async fn a_full_disk_fails_every_write_and_loses_nothing() {
    let small = PathBuf::from(std::env::var_os("NERVE_SMALL_DIR").expect("set NERVE_SMALL_DIR"));
    let written = Written::new(small.join("home")).await;
    let filler = small.join("filler");
    let mut file = fs::File::create(&filler).unwrap();
    let chunk = [0_u8; 4096];
    let mut filled = 0;
    while std::io::Write::write_all(&mut file, &chunk).is_ok() {
        filled += chunk.len();
        assert!(filled < 64 << 20, "NERVE_SMALL_DIR is not small");
    }
    written.all_fail().await;
    insert(&written.db, 1 << 20).await.unwrap_err();
    assert_eq!(rows(&written.db).await, (1, "ok".to_owned()));
    drop(file);
    fs::remove_file(&filler).unwrap();
    written.all_succeed().await;
    written.db.close();
}

#[tokio::test]
async fn a_read_only_home_fails_every_write_and_loses_nothing() {
    let root = tempfile::tempdir().unwrap();
    let written = Written::new(root.path().join("home")).await;
    written.db.close();
    let directories = ["files", "secrets"].map(|name| written.home.join(name));
    let database = written.home.join("files/db.sqlite");
    let lines = written.home.join("files/lines.jsonl");
    for directory in &directories {
        set_mode(directory, 0o500).unwrap();
    }
    // An append needs a writable file, not a writable directory.
    set_mode(&lines, 0o400).unwrap();
    set_mode(&database, 0o400).unwrap();
    // Root writes anyway; there is then nothing to see.
    if fs::File::create(directories[0].join("probe")).is_err() {
        written.all_fail().await;
        assert!(open_database(&database).is_err());
    }
    for directory in &directories {
        set_mode(directory, 0o700).unwrap();
    }
    set_mode(&lines, 0o600).unwrap();
    set_mode(&database, 0o600).unwrap();
    let db = open_database(&database).unwrap();
    assert_eq!(rows(&db).await, (1, "ok".to_owned()));
    db.close();
}
