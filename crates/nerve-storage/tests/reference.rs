//! The comparison scenarios of area 03 against the released TypeScript server. They need a
//! built reference checkout and Node 24, so they run only on request:
//!
//! `NERVE_REFERENCE=<checkout> cargo test -p nerve-storage --test reference -- --ignored`

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use nerve_storage::StorageError;
use nerve_storage::db::Db;
use nerve_storage::files::set_mode;
use nerve_storage::home::{Home, HomeClass};
use nerve_storage::lock::HomeLock;
use nerve_storage::migrator::Migrator;
use nerve_storage::paths::HomePaths;
use nerve_storage::secrets::SecretStore;
use nerve_storage::token::ensure_local_token;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn manifest_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn bundle() -> PathBuf {
    manifest_dir().join("../../js/migrator/dist/main.js")
}

fn migrator() -> Migrator {
    Migrator {
        node: "node".into(),
        script: bundle(),
    }
}

fn helper(command: &str, home: &Path, argument: &str) -> Command {
    let reference = std::env::var_os("NERVE_REFERENCE").expect("set NERVE_REFERENCE");
    let mut node = Command::new("node");
    node.arg(manifest_dir().join("tests/reference.mjs"))
        .arg(reference)
        .arg(command)
        .arg(home)
        .arg(argument);
    node
}

fn reference(command: &str, home: &Path, argument: &str) -> Value {
    let output = helper(command, home, argument).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    serde_json::from_str(text.trim())
        .unwrap_or_else(|_| panic!("{command}: {}", String::from_utf8_lossy(&output.stderr)))
}

fn open_database(home: &Path) -> Db {
    Db::open(
        HomePaths::new(home).sqlite,
        Arc::new(|message: &str| panic!("{message}")),
    )
    .unwrap()
}

/// The storage phase of a start: token, preparation, secrets.
async fn start(home: &Path) -> Result<String, StorageError> {
    let token = ensure_local_token(home).await?;
    let lock = HomeLock::try_acquire(home)?;
    let prepared = Home::new(&lock)
        .prepare(
            HomeClass::Standard,
            &migrator(),
            |_| {},
            &CancellationToken::new(),
        )
        .await?;
    SecretStore::new(home)
        .initialize_or_validate(prepared.unfinished)
        .await
        .unwrap();
    Ok(token)
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn the_reference_reads_a_home_rust_created() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let token = start(&home).await.unwrap();
    SecretStore::new(&home)
        .set("fixture", "from rust")
        .await
        .unwrap();
    open_database(&home).close();
    assert_eq!(
        reference("read", &home, ""),
        json!({"token": token, "pending": [], "secret": "from rust", "probe": [], "report": false})
    );
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn rust_reads_a_home_the_reference_created() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let created = reference("initialize", &home, "from node");
    assert_eq!(created["token"], start(&home).await.unwrap().as_str());
    let secret = SecretStore::new(&home).get("fixture").await.unwrap();
    assert_eq!(secret.as_deref(), Some("from node"));
    open_database(&home).close();
}

/// A start, a row and a secret of the new storage code, after what is there was read.
async fn use_from_rust(home: &Path, mark: &str, token: &str, probe: &mut Vec<String>) {
    assert_eq!(start(home).await.unwrap(), token, "{mark}");
    let secrets = SecretStore::new(home);
    let secret = secrets.get("fixture").await.unwrap();
    assert_eq!(secret.as_ref(), probe.last(), "{mark}");
    let db = open_database(home);
    let value = mark.to_owned();
    let rows = db
        .call(move |session| {
            let conn = session.conn();
            conn.execute_batch("CREATE TABLE IF NOT EXISTS probe (value TEXT)")?;
            let rows = conn
                .prepare("SELECT value FROM probe ORDER BY rowid")?
                .query_map([], |row| row.get(0))?
                .collect::<Result<Vec<String>, _>>()?;
            conn.execute("INSERT INTO probe VALUES (?1)", [value])?;
            Ok::<_, nerve_storage::db::DbError>(rows)
        })
        .await
        .unwrap();
    db.close();
    assert_eq!(&rows, probe, "{mark}");
    secrets.set("fixture", mark).await.unwrap();
    probe.push(mark.to_owned());
}

fn use_from_reference(home: &Path, mark: &str, token: &str, probe: &mut Vec<String>) {
    probe.push(mark.to_owned());
    assert_eq!(
        reference("write", home, mark),
        json!({"token": token, "pending": [], "secret": mark, "probe": probe, "report": false}),
        "{mark}"
    );
}

/// Three turns of each, on one home.
async fn take_turns(home: &Path, token: &str, rust_first: bool, probe: &mut Vec<String>) {
    let manifest = std::fs::read(home.join("manifest.json")).unwrap();
    for turn in 0..6 {
        let mark = format!("turn {turn}");
        if (turn % 2 == 0) == rust_first {
            use_from_rust(home, &mark, token, probe).await;
        } else {
            use_from_reference(home, &mark, token, probe);
        }
        assert_eq!(
            std::fs::read(home.join("manifest.json")).unwrap(),
            manifest,
            "{mark}"
        );
    }
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn a_new_home_goes_back_and_forth() {
    let root = tempfile::tempdir().unwrap();

    let home = root.path().join("by-rust");
    let token = start(&home).await.unwrap();
    let mut probe = Vec::new();
    use_from_rust(&home, "first", &token, &mut probe).await;
    take_turns(&home, &token, false, &mut probe).await;

    let home = root.path().join("by-reference");
    let created = reference("initialize", &home, "first");
    let token = created["token"].as_str().unwrap();
    let mut probe = Vec::new();
    use_from_reference(&home, "second", token, &mut probe);
    take_turns(&home, token, true, &mut probe).await;
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn an_upgraded_home_goes_back_and_forth() {
    for by_rust in [true, false] {
        let fixture = Fixture::new();
        let token = std::fs::read_to_string(fixture.home.join("secrets/daemon-token")).unwrap();
        let token = token.trim();
        let mut probe = Vec::new();
        // The fixture has no credential store; a home of a release always has one.
        SecretStore::new(&fixture.home).initialize().await.unwrap();
        if by_rust {
            start(&fixture.home).await.unwrap();
            take_turns(&fixture.home, token, false, &mut probe).await;
        } else {
            let released = reference("migrate", &fixture.home, "");
            assert!(released["error"].is_null(), "{released}");
            take_turns(&fixture.home, token, true, &mut probe).await;
        }
        fixture.remove();
    }
}

/// Run by the test below in a process of its own, which is killed.
#[tokio::test]
#[ignore = "a helper process"]
async fn writes_and_waits_to_be_killed() {
    let Some(home) = std::env::var_os("NERVE_KILL_HOME") else {
        return;
    };
    let db = open_database(Path::new(&home));
    db.call(|session| {
        session
            .conn()
            .execute_batch("CREATE TABLE probe (value TEXT); INSERT INTO probe VALUES ('kept')")?;
        Ok::<_, nerve_storage::db::DbError>(())
    })
    .await
    .unwrap();
    println!("written");
    std::io::stdout().flush().unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn the_reference_opens_a_database_left_by_a_killed_server() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    start(&home).await.unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "writes_and_waits_to_be_killed",
            "--ignored",
            "--nocapture",
        ])
        .env("NERVE_KILL_HOME", &home)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    wait_for(&mut child, "written");
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(home.join("data/nerve.sqlite-wal").metadata().unwrap().len() > 0);
    assert_eq!(reference("read", &home, "")["probe"], json!(["kept"]));
}

fn wait_for(child: &mut Child, needle: &str) -> String {
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    lines
        .find_map(|line| Some(line.unwrap()).filter(|line| line.contains(needle)))
        .expect("the helper process ended early")
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn the_home_lock_excludes_both_ways() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");

    let lock = HomeLock::try_acquire(&home).unwrap();
    assert_eq!(
        reference("lock", &home, "")["error"],
        format!(
            "Nerve storage is locked by live process {}.",
            std::process::id()
        )
    );
    drop(lock);

    let mut holder = helper("lock", &home, "")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let held: Value = serde_json::from_str(&wait_for(&mut holder, "held")).unwrap();
    let refused = HomeLock::try_acquire(&home).err().unwrap();
    assert_eq!(
        refused.to_string(),
        format!("Nerve storage is locked by live process {}.", held["held"])
    );
    drop(holder.stdin.take());
    holder.wait().unwrap();
    HomeLock::try_acquire(&home).unwrap();
}

type Make<'a> = Box<dyn Fn(&Path) + 'a>;

fn write(home: &Path, path: &str, contents: &str) {
    let path = home.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
}

fn baseline_database(home: &Path, ids: &[&str]) {
    write(home, "data/.keep", "");
    let db = nerve_storage::db::rusqlite::Connection::open(home.join("data/nerve.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE storage_migrations (id TEXT, ordinal INTEGER)")
        .unwrap();
    for (ordinal, id) in ids.iter().enumerate() {
        db.execute(
            "INSERT INTO storage_migrations VALUES (?1, ?2)",
            nerve_storage::db::rusqlite::params![id, ordinal as i64],
        )
        .unwrap();
    }
}

#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn refused_homes_give_the_same_messages_and_stay_unchanged() {
    let manifest = |rest: &str| format!(r#"{{"format":"nerve-home",{rest}}}"#);
    let entry = |id: &str| {
        format!(
            r#"{{"id":"{id}","checksum":"{}","appliedAt":"2026-01-01T00:00:00.000Z"}}"#,
            "0".repeat(64)
        )
    };
    let ledger = |id: &str| {
        manifest(&format!(
            r#""version":2,"homeClass":"standard","migrations":[{}]"#,
            entry(id)
        ))
    };
    let cases: Vec<(&str, Make)> = vec![
        ("layout", Box::new(|home: &Path| write(home, "stray", ""))),
        (
            "manifest",
            Box::new(|home: &Path| write(home, "manifest.json", "{}")),
        ),
        (
            "unknown step",
            Box::new(move |home: &Path| write(home, "manifest.json", &ledger("9999-later"))),
        ),
        (
            "checksum",
            Box::new(move |home: &Path| {
                write(home, "manifest.json", &ledger("0001-conversation-core"));
            }),
        ),
        (
            "too old",
            Box::new(move |home: &Path| {
                write(home, "manifest.json", &manifest(r#""version":1"#));
                baseline_database(home, &["0001-nerve-home-v1"]);
            }),
        ),
    ];
    for (name, make) in cases {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir(&home).unwrap();
        make(&home);
        // A home with a manifest has a token.
        if home.join("manifest.json").exists() {
            write_token(&home);
        }
        let before = reference("digest", &home, "");
        let rust = start(&home).await.err().unwrap().to_string();
        let after_rust = reference("digest", &home, "");
        let released = reference("migrate", &home, "");
        assert_eq!(released["error"], rust.as_str(), "{name}");
        // Only the legacy admission writes, inside the frozen code: its report, whose
        // stack names the files of the build that wrote it.
        same(
            &without_report(after_rust.clone()),
            &without_report(reference("digest", &home, "")),
            name,
        );
        if name != "too old" {
            assert_eq!(before, after_rust, "{name}");
        }
    }
}

/// The token a home with a manifest has. Both servers make it private.
fn write_token(home: &Path) {
    write(home, "secrets/daemon-token", "nt_fixture\n");
    set_mode(&home.join("secrets/daemon-token"), 0o600).unwrap();
}

fn without_report(digest: Value) -> Vec<String> {
    serde_json::from_value::<Vec<String>>(digest)
        .unwrap()
        .into_iter()
        .filter(|line| !line.starts_with("migrations/last-failure.json"))
        .collect()
}

/// Shows only what differs: a home has many lines.
#[track_caller]
fn same(left: &[String], right: &[String], context: &str) {
    let only = |a: &[String], b: &[String]| {
        a.iter()
            .filter(|line| !b.contains(line))
            .cloned()
            .collect::<Vec<_>>()
    };
    let (left_only, right_only) = (only(left, right), only(right, left));
    assert!(
        left_only.is_empty() && right_only.is_empty(),
        "{context}\nonly left: {left_only:#?}\nonly right: {right_only:#?}"
    );
}

#[cfg(unix)]
/// A copy of the version 1 fixture at its original path, which its records name.
struct Fixture {
    home: PathBuf,
    pristine: PathBuf,
}

#[cfg(unix)]
impl Fixture {
    fn new() -> Self {
        let none = Path::new("-");
        let home = PathBuf::from(reference("fixture", none, "").as_str().unwrap());
        write_token(&home);
        let pristine = home.with_file_name("pristine");
        let fixture = Fixture { home, pristine };
        copy(&fixture.home, &fixture.pristine);
        fixture
    }

    fn restore(&self) {
        std::fs::remove_dir_all(&self.home).unwrap();
        let _ = std::fs::remove_file(nerve_storage::lock::lock_path(&self.home));
        copy(&self.pristine, &self.home);
    }

    fn remove(self) {
        std::fs::remove_dir_all(self.home.parent().unwrap()).unwrap();
    }
}

#[cfg(unix)]
fn copy(from: &Path, to: &Path) {
    let status = Command::new("cp")
        .arg("-a")
        .arg(from)
        .arg(to)
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(unix)]
async fn upgrade(home: &Path) {
    let lock = HomeLock::try_acquire(home).unwrap();
    Home::new(&lock)
        .prepare(
            HomeClass::Standard,
            &migrator(),
            |_| {},
            &CancellationToken::new(),
        )
        .await
        .unwrap();
}

#[cfg(unix)]
/// Without the directories only a start creates, and without the two receipts that hash
/// the bytes of the database, which hold random ids.
fn migrated(digest: Value) -> Vec<String> {
    serde_json::from_value::<Vec<String>>(digest)
        .unwrap()
        .into_iter()
        .filter(|line| {
            let path = line.split(' ').next().unwrap();
            !path.ends_with('/')
                && !path.ends_with("/committed.json")
                && !path.ends_with("/database/receipt.json")
        })
        .collect()
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "needs NERVE_REFERENCE"]
async fn a_legacy_home_upgrades_like_the_reference_even_when_killed() {
    use std::os::unix::process::ExitStatusExt;

    let fixture = Fixture::new();
    let released = reference("migrate", &fixture.home, "");
    assert!(released["error"].is_null(), "{released}");
    let expected = migrated(reference("digest", &fixture.home, ""));

    fixture.restore();
    upgrade(&fixture.home).await;
    same(
        &migrated(reference("digest", &fixture.home, "")),
        &expected,
        "bundle",
    );

    // Kill the migrator by closing its stdin, as a dead server does, at later and later
    // points until it finishes first; each time the next start completes the upgrade.
    let mut interrupted = 0;
    for delay in (0..).map(|step| Duration::from_millis(150 + step * 60)) {
        fixture.restore();
        let mut child = Command::new("node")
            .arg(bundle())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let request = json!({"op": "migrate", "home": fixture.home});
        writeln!(stdin, "{request}").unwrap();
        std::thread::sleep(delay);
        drop(stdin);
        let status = child.wait().unwrap();
        // It was done before its parent was gone.
        if status.success() {
            break;
        }
        assert_eq!(status.signal(), Some(9), "it must not outlive its parent");
        interrupted += 1;
        upgrade(&fixture.home).await;
        same(
            &migrated(reference("digest", &fixture.home, "")),
            &expected,
            &format!("killed after {delay:?}"),
        );
    }
    assert!(interrupted > 3, "{interrupted}");
    fixture.remove();
}
