use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::*;

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&fs::metadata(path).unwrap().permissions()) & 0o777
}

#[tokio::test]
async fn writes_of_one_path_run_in_call_order_without_being_awaited() {
    let directory = folder();
    let path = directory.path().join("nested/value");
    let mut last = None;
    for number in 0..40 {
        // A different spelling of the same file shares the queue.
        let spelled = directory.path().join(if number % 2 == 0 {
            "nested/value"
        } else {
            "nested/./x/../value"
        });
        last = Some(atomic_write(
            &spelled,
            number.to_string().into(),
            WriteOptions::default(),
        ));
    }
    assert_eq!(last.unwrap().await.unwrap(), None);
    assert_eq!(fs::read_to_string(&path).unwrap(), "39");
    assert_eq!(names(path.parent().unwrap()), ["value"]);
}

#[tokio::test]
async fn a_path_lock_holds_back_later_mutations_and_survives_failures() {
    let directory = folder();
    let path = directory.path().join("log");
    let (release, released) = tokio::sync::oneshot::channel::<()>();
    let held = tokio::spawn(with_path_lock(&path, {
        let path = path.clone();
        async move {
            released.await.unwrap();
            fs::write(&path, "held\n").unwrap();
        }
    }));
    let read = tokio::spawn(read_text_consistent(&path));
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(!read.is_finished());
    release.send(()).unwrap();
    held.await.unwrap();
    assert_eq!(read.await.unwrap().unwrap(), "held\n");

    let failed = atomic_replace(
        &path,
        |_| Ok(WriteOptions::default()),
        |file| {
            file.write_all(b"partial")?;
            Err(io::Error::other("stop"))
        },
    );
    let next = append_json_lines(&path, &[json!({"v": 1})], None);
    assert!(failed.await.is_err());
    next.await.unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "held\n{\"v\":1}\n");
    assert_eq!(names(directory.path()), ["log"]);
}

#[tokio::test]
async fn directory_durability_reports_the_sync() {
    let directory = folder();
    let path = directory.path().join("secret");
    let sync = atomic_write(&path, "x".into(), WriteOptions::private())
        .await
        .unwrap();
    assert!(sync.is_some());
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o600);
}

#[tokio::test]
async fn the_mode_can_follow_the_file_that_is_there() {
    let directory = folder();
    let path = directory.path().join("script");
    fs::write(&path, "old").unwrap();
    set_mode(&path, 0o700).unwrap();
    let kept = atomic_replace(
        &path,
        |resolved| {
            let metadata = fs::metadata(resolved)?;
            #[cfg(unix)]
            let mode =
                Some(std::os::unix::fs::PermissionsExt::mode(&metadata.permissions()) & 0o777);
            #[cfg(not(unix))]
            let mode = None;
            let _ = metadata;
            Ok(WriteOptions {
                mode,
                durability: Durability::None,
            })
        },
        |file| file.write_all(b"new"),
    );
    kept.await.unwrap();
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o700);
}

#[tokio::test]
async fn create_if_missing_never_replaces() {
    let directory = folder();
    let path = directory.path().join("secrets/token");
    create_if_missing(&path, "first".into(), Some(0o600))
        .await
        .unwrap();
    create_if_missing(&path, "second".into(), Some(0o600))
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "first");
    assert_eq!(names(path.parent().unwrap()), ["token"]);
    #[cfg(unix)]
    assert_eq!(mode(&path), 0o600);
}

#[test]
fn the_blocking_write_needs_no_runtime() {
    let directory = folder();
    let path = directory.path().join("made/daemon.json");
    atomic_write_blocking(&path, b"{}", WriteOptions::private(), Some(0o700)).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"{}");
    #[cfg(unix)]
    assert_eq!(mode(path.parent().unwrap()), 0o700);
}

#[test]
fn temporary_names_have_the_released_form() {
    let name = temporary_path(Path::new("/home/daemon.json"));
    let name = name.file_name().unwrap().to_str().unwrap();
    let parts: Vec<&str> = name.split('.').collect();
    assert_eq!(parts.len(), 8, "{name}");
    assert_eq!(
        [parts[0], parts[1], parts[2], parts[7]],
        ["", "daemon", "json", "tmp"]
    );
    assert_eq!(parts[6].len(), 8);
}

#[test]
fn transient_rename_errors_are_retried_with_doubling_delays() {
    #[cfg(unix)]
    let (transient, fatal) = (libc::EBUSY, libc::ENOENT);
    #[cfg(windows)]
    let (transient, fatal) = (32, 2);
    let delays = Arc::new(Mutex::new(Vec::new()));
    let mut attempts = 0;
    let result = rename::retry(
        || {
            attempts += 1;
            Err(io::Error::from_raw_os_error(transient))
        },
        |delay| delays.lock().unwrap().push(delay.as_millis()),
    );
    assert!(result.is_err());
    assert_eq!(attempts, 8);
    assert_eq!(*delays.lock().unwrap(), [10, 20, 40, 80, 160, 320, 640]);

    let mut attempts = 0;
    let result = rename::retry(
        || {
            attempts += 1;
            Err(io::Error::from_raw_os_error(fatal))
        },
        |_| panic!("no wait"),
    );
    assert!(result.is_err());
    assert_eq!(attempts, 1);
}

#[tokio::test]
async fn documents_are_written_like_json_stringify_and_read_like_node() {
    let directory = folder();
    let path = directory.path().join("doc.json");
    let value = json!({"b": 1, "2": [], "a": {}});
    atomic_write_json(&path, &value, None).await.unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "{\n  \"2\": [],\n  \"b\": 1,\n  \"a\": {}\n}\n"
    );
    assert_eq!(read_json::<Value>(&path).await.unwrap(), Some(value));
    assert_eq!(
        read_json::<Value>(directory.path().join("no"))
            .await
            .unwrap(),
        None
    );

    fs::write(&path, b"{\"a\":\"\\ud800\",\"a\":\"\xff\"}").unwrap();
    assert_eq!(
        read_json::<Value>(&path).await.unwrap(),
        Some(json!({"a": "\u{fffd}"}))
    );
    fs::write(&path, "\u{feff}{}").unwrap();
    assert!(read_json::<Value>(&path).await.is_err());
    assert!(read_json::<Value>(directory.path()).await.is_err());
}

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Record {
    value: u32,
}

#[tokio::test]
async fn bad_lines_are_skipped() {
    let directory = folder();
    let path = directory.path().join("log.jsonl");
    fs::write(
        &path,
        "{\"value\":1}\r\nnot json\n\u{a0}\n{\"value\":\"x\"}\n{\"value\":3}",
    )
    .unwrap();
    let expected = [Record { value: 1 }, Record { value: 3 }];
    assert_eq!(read_json_lines::<Record>(&path).await.unwrap(), expected);
    assert_eq!(
        read_json_lines_tail::<Record>(&path, 5).await.unwrap(),
        expected
    );
    assert!(
        read_json_lines_tail::<Record>(&path, 0)
            .await
            .unwrap()
            .is_empty()
    );
    let missing = directory.path().join("missing");
    assert!(
        read_json_lines::<Record>(&missing)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        read_json_lines_tail::<Record>(&missing, 1)
            .await
            .unwrap()
            .is_empty()
    );
    append_json_lines::<Record>(&missing, &[], None)
        .await
        .unwrap();
    assert!(!missing.exists());
}

#[tokio::test]
async fn reverse_reads_cross_chunks_and_stop_early() {
    let directory = folder();
    let path = directory.path().join("log.jsonl");
    let records: Vec<Value> = (0..4000)
        .map(|index| json!({"index": index, "text": format!("{}–{index}", "x".repeat(31))}))
        .collect();
    append_json_lines(&path, &records, Some(0o600))
        .await
        .unwrap();

    let tail = read_json_lines_tail::<Value>(&path, 3000).await.unwrap();
    assert_eq!(tail, records[1000..]);

    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    let size = fs::metadata(&path).unwrap().len();
    let last = nerve_compat::json::stringify(&records[3999]).unwrap().len() as u64 + 1;
    visit_json_lines_reverse(&path, Some(size - last), move |value: Value| {
        let mut seen = record.lock().unwrap();
        seen.push(value["index"].as_u64().unwrap());
        seen.len() < 3
    })
    .await
    .unwrap();
    assert_eq!(*seen.lock().unwrap(), [3998, 3997, 3996]);
}

#[test]
fn each_transient_code_is_retried_until_it_passes() {
    #[cfg(unix)]
    let codes = [libc::EPERM, libc::EACCES, libc::EBUSY];
    #[cfg(windows)]
    let codes = [5, 32, 33];
    for code in codes {
        let mut attempts = 0;
        let mut delays = Vec::new();
        rename::retry(
            || {
                attempts += 1;
                if attempts < 3 {
                    Err(io::Error::from_raw_os_error(code))
                } else {
                    Ok(())
                }
            },
            |delay| delays.push(delay.as_millis()),
        )
        .unwrap();
        assert_eq!((attempts, delays.as_slice()), (3, [10, 20].as_slice()));
    }
}

#[tokio::test]
async fn a_failed_replacement_leaves_no_temporary_file() {
    let directory = folder();
    // A directory with contents cannot be replaced by a file, and that is not transient.
    let taken = directory.path().join("state.json");
    fs::create_dir(&taken).unwrap();
    fs::write(taken.join("kept"), "").unwrap();
    let options = WriteOptions::default();
    let failed = atomic_write(&taken, b"failed".to_vec(), options).await;
    assert!(failed.is_err());
    assert_eq!(names(directory.path()), ["state.json"]);

    fs::remove_dir_all(&taken).unwrap();
    let options = WriteOptions::default();
    atomic_write(&taken, b"ready".to_vec(), options)
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(&taken).unwrap(), "ready");
    assert_eq!(names(directory.path()), ["state.json"]);
}

#[tokio::test]
async fn a_relative_and_an_absolute_spelling_share_one_queue() {
    let order = Arc::new(Mutex::new(Vec::new()));
    let (release, blocked) = tokio::sync::oneshot::channel::<()>();
    let log = Arc::clone(&order);
    let first = tokio::spawn(with_path_lock(
        Path::new("relative-state.json"),
        async move {
            log.lock().unwrap().push("first:start");
            blocked.await.unwrap();
            log.lock().unwrap().push("first:end");
        },
    ));
    let log = Arc::clone(&order);
    let absolute = std::env::current_dir().unwrap().join("relative-state.json");
    let second = tokio::spawn(with_path_lock(&absolute, async move {
        log.lock().unwrap().push("second");
    }));
    tokio::task::yield_now().await;
    assert_eq!(*order.lock().unwrap(), ["first:start"]);
    release.send(()).unwrap();
    first.await.unwrap();
    second.await.unwrap();
    assert_eq!(
        *order.lock().unwrap(),
        ["first:start", "first:end", "second"]
    );
}

#[tokio::test]
async fn every_durability_writes_the_same_bytes() {
    let directory = folder();
    for (name, durability) in [
        ("none", Durability::None),
        ("file", Durability::File),
        ("directory", Durability::Directory),
    ] {
        let options = WriteOptions {
            durability,
            ..WriteOptions::default()
        };
        let path = directory.path().join(name);
        atomic_write(&path, name.as_bytes().to_vec(), options)
            .await
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), name);
    }
    let options = WriteOptions {
        durability: Durability::None,
        ..WriteOptions::default()
    };
    let nested = directory.path().join("sync/nested.txt");
    atomic_write_blocking(&nested, b"sync", options, None).unwrap();
    assert_eq!(fs::read_to_string(&nested).unwrap(), "sync");
    assert_eq!(
        names(directory.path()),
        ["directory", "file", "none", "sync"]
    );
}

#[tokio::test]
async fn a_document_of_the_wrong_shape_is_not_read_as_missing() {
    let directory = folder();
    let path = directory.path().join("bad.json");
    fs::write(&path, r#"{"value":"x"}"#).unwrap();
    assert!(read_json::<Record>(&path).await.is_err());
}

#[tokio::test]
async fn batches_are_appended_whole_and_in_call_order() {
    let directory = folder();
    let path = directory.path().join("records.jsonl");
    let first = append_json_lines(&path, &[Record { value: 1 }, Record { value: 2 }], None);
    let second = append_json_lines(&path, &[Record { value: 3 }, Record { value: 4 }], None);
    let (second, first) = tokio::join!(second, first);
    first.unwrap();
    second.unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "{\"value\":1}\n{\"value\":2}\n{\"value\":3}\n{\"value\":4}\n"
    );
}

#[tokio::test]
async fn a_consistent_read_waits_for_the_write_before_it() {
    let directory = folder();
    let path = directory.path().join("records.jsonl");
    let (release, released) = tokio::sync::oneshot::channel::<()>();
    let (started, partial) = tokio::sync::oneshot::channel::<()>();
    let target = path.clone();
    let append = tokio::spawn(with_path_lock(&path, async move {
        fs::write(&target, "{\"value\":").unwrap();
        started.send(()).unwrap();
        released.await.unwrap();
        fs::write(&target, "{\"value\":1}\n").unwrap();
    }));
    partial.await.unwrap();
    let read = tokio::spawn(read_text_consistent(&path));
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(!read.is_finished());
    release.send(()).unwrap();
    assert_eq!(read.await.unwrap().unwrap(), "{\"value\":1}\n");
    append.await.unwrap();
}

#[tokio::test]
async fn a_reverse_visit_skips_bad_lines_and_a_missing_file() {
    let directory = folder();
    let path = directory.path().join("records.jsonl");
    fs::write(&path, "{\"value\":1}\nnot-json\n\n{\"value\":2}").unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    visit_json_lines_reverse(&path, None, move |value: Record| {
        record.lock().unwrap().push(value.value);
        true
    })
    .await
    .unwrap();
    assert_eq!(*seen.lock().unwrap(), [2, 1]);
    visit_json_lines_reverse(directory.path().join("missing"), None, |_: Record| {
        panic!("a missing file has no values")
    })
    .await
    .unwrap();
}
