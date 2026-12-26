//! `async-bash` and `background-tasks`: log pages, the completion notice and deletion.

use super::fakes::{Harness, eventually, text};
use crate::ports::{BackgroundProcess, PortError, PortResult, ProcessEnd, ProcessExit};
use async_trait::async_trait;
use nerve_contracts::{AsyncBash, AsyncBashStatus};
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::watch;

struct Command {
    output: PathBuf,
    exit: watch::Receiver<Option<(ProcessEnd, Option<i64>)>>,
}

#[async_trait]
impl BackgroundProcess for Command {
    fn process_ref(&self) -> &str {
        "old-ref"
    }
    fn output_file(&self) -> &Path {
        &self.output
    }
    async fn wait(&self) -> PortResult<ProcessExit> {
        let mut exit = self.exit.clone();
        let end = *exit
            .wait_for(Option::is_some)
            .await
            .map_err(|_| PortError::new("lost"))?;
        let (status, exit_code) = end.ok_or_else(|| PortError::new("lost"))?;
        Ok(ProcessExit { exit_code, status })
    }
    async fn cancel(&self) -> PortResult<()> {
        Ok(())
    }
}

struct Adopted {
    conversation: String,
    bash: String,
    output: PathBuf,
    exit: watch::Sender<Option<(ProcessEnd, Option<i64>)>>,
}

async fn adopted(h: &Harness, output: &[u8]) -> Adopted {
    let conversation = h.conversation().await;
    let folder = h
        .data_dir
        .join(format!("conversations/{conversation}/tool-calls/tool_2"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("output.txt");
    std::fs::write(&file, output).unwrap();
    let (exit, receiver) = watch::channel(None);
    let process = Arc::new(Command {
        output: file.clone(),
        exit: receiver,
    });
    let bash = h
        .engine
        .adopt_command(
            &conversation,
            "tool_2",
            "echo hello".into(),
            "/work".into(),
            process,
        )
        .await
        .unwrap();
    Adopted {
        conversation,
        bash,
        output: file,
        exit,
    }
}

async fn pending_work(h: &Harness, conversation: &str) -> bool {
    let id = conversation.to_owned();
    h.db(move |db| {
        crate::store::conversations::summary(db, &id)
            .unwrap()
            .unwrap()
            .pending_work
    })
    .await
}

async fn row(h: &Harness, run: &Adopted) -> AsyncBash {
    let id = run.bash.clone();
    h.db(move |db| crate::store::async_bash::get(db, &id).unwrap().unwrap())
        .await
}

/// `(text, offset, next offset, total bytes)` of a log page.
async fn page(
    h: &Harness,
    run: &Adopted,
    offset: Option<u64>,
    limit: Option<u64>,
) -> (String, u64, u64, u64) {
    let (_, page) = h
        .engine
        .command_log_page(&run.conversation, &run.bash, offset, limit)
        .await
        .unwrap();
    (page.text, page.offset, page.next_offset, page.total_bytes)
}

fn append(file: &Path, bytes: &[u8]) {
    let mut file = std::fs::OpenOptions::new().append(true).open(file).unwrap();
    file.write_all(bytes).unwrap();
}

#[tokio::test]
async fn history_tails_and_appends_byte_pages() {
    let h = Harness::new().await;
    let run = adopted(&h, b"0123456789").await;
    assert_eq!(
        page(&h, &run, None, Some(4)).await,
        ("6789".into(), 6, 10, 10)
    );
    assert_eq!(page(&h, &run, Some(0), Some(4)).await.0, "0123");
    append(&run.output, b"abc");
    assert_eq!(
        page(&h, &run, Some(10), None).await,
        ("abc".into(), 10, 13, 13)
    );
    assert_eq!(page(&h, &run, Some(999), None).await.2, 13);
}

#[tokio::test]
async fn log_pages_enforce_ownership_and_the_byte_budget() {
    let h = Harness::new().await;
    let run = adopted(&h, &[b'a'; 100_000]).await;
    let first = page(&h, &run, None, None).await;
    assert_eq!((first.0.len(), first.3), (65_536, 100_000));
    for (conversation, bash) in [
        ("foreign", run.bash.as_str()),
        (&run.conversation, "unknown"),
    ] {
        let error = h
            .engine
            .command_log_page(conversation, bash, None, None)
            .await
            .unwrap_err();
        assert!(error.message.contains("Async bash not found"));
    }
    let large = h
        .engine
        .command_log_page(&run.conversation, &run.bash, None, Some(65_537))
        .await;
    assert!(large.is_err());
}

#[tokio::test]
async fn pages_skip_partial_starts_and_keep_partial_ends() {
    let h = Harness::new().await;
    let run = adopted(&h, "a😀éZ".as_bytes()).await;
    assert_eq!(page(&h, &run, None, Some(5)).await, ("éZ".into(), 5, 8, 8));
    assert_eq!(page(&h, &run, Some(0), Some(4)).await.0, "a");
    assert_eq!(
        page(&h, &run, Some(1), Some(4)).await,
        ("😀".into(), 1, 5, 8)
    );
    std::fs::write(&run.output, [0x61, 0xf0, 0x9f]).unwrap();
    assert_eq!(page(&h, &run, Some(0), None).await.2, 1);
    append(&run.output, &[0x98, 0x80]);
    assert_eq!(page(&h, &run, Some(1), None).await.0, "😀");
}

#[tokio::test]
async fn missing_output_is_empty_and_unsafe_files_are_refused() {
    let h = Harness::new().await;
    let run = adopted(&h, b"hello").await;
    std::fs::remove_file(&run.output).unwrap();
    assert_eq!(page(&h, &run, None, None).await, (String::new(), 0, 0, 0));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc/passwd", &run.output).unwrap();
        let error = h
            .engine
            .command_log_page(&run.conversation, &run.bash, None, None)
            .await
            .unwrap_err();
        assert_eq!(error.message, "Unable to read log asset");
    }
    let error = h.engine.asset_path("../outside/output.txt").unwrap_err();
    assert!(error.message.contains("Invalid managed asset path"));
}

#[tokio::test]
async fn a_finished_command_queues_one_notice_with_its_exit_code() {
    for (end, exit_code, status, outcome) in [
        (
            ProcessEnd::Completed,
            Some(0),
            AsyncBashStatus::Completed,
            "completed",
        ),
        (
            ProcessEnd::Failed,
            Some(7),
            AsyncBashStatus::Failed,
            "failed",
        ),
        (
            ProcessEnd::Cancelled,
            None,
            AsyncBashStatus::Cancelled,
            "cancelled",
        ),
    ] {
        let h = Harness::new().await;
        let run = adopted(&h, b"hello").await;
        h.engine.pause(&run.conversation).await.unwrap();
        run.exit.send_replace(Some((end, exit_code)));
        eventually!(row(&h, &run).await.status == status);
        assert_eq!(row(&h, &run).await.exit_code, exit_code);
        let snapshot = h.engine.snapshot(&run.conversation).await.unwrap();
        assert!(
            !pending_work(&h, &run.conversation).await,
            "a paused queue is no pending work"
        );
        let queue = serde_json::to_value(&snapshot.queue).unwrap();
        assert_eq!(queue.as_array().unwrap().len(), 1);
        let notice = &queue[0]["content"];
        assert_eq!(notice["subtype"], "task_result");
        assert_eq!(notice["task"]["kind"], "bash");
        assert_eq!(notice["task"]["id"], run.bash.as_str());
        assert_eq!(notice["task"]["exitCode"], json!(exit_code));
        assert_eq!(notice["outcome"], outcome);
        assert_eq!(notice["producer"], run.bash.as_str());
        let body = notice["text"].as_str().unwrap();
        assert!(body.starts_with("echo hello\n"), "{body}");
        assert!(body.ends_with("hello"), "{body}");
        h.respond(text("noticed"));
        h.engine.resume(&run.conversation).await.unwrap();
        h.until(&run.conversation, |s| s.queue.is_empty()).await;
        eventually!(!pending_work(&h, &run.conversation).await);
    }
}

#[tokio::test]
async fn a_notice_that_cannot_be_queued_keeps_the_command_unsettled() {
    let h = Harness::new().await;
    let run = adopted(&h, b"hello").await;
    h.engine
        .unit(|unit| {
            unit.db.execute_batch(
                "CREATE TRIGGER full BEFORE INSERT ON input_queue \
                 BEGIN SELECT RAISE(ABORT, 'queue full'); END",
            )?;
            Ok(())
        })
        .await
        .unwrap();
    run.exit
        .send_replace(Some((ProcessEnd::Completed, Some(0))));
    // The watcher gives its handle up after the failed settle.
    eventually!(!h.engine.live().commands.contains_key(&run.bash));
    assert_eq!(row(&h, &run).await.status, AsyncBashStatus::Running);
}

#[tokio::test]
async fn deletion_cancels_nothing_that_cannot_be_verified() {
    let h = Harness::new().await;
    let run = adopted(&h, b"hello").await;
    // Forget the live handle, as after a restart.
    run.exit
        .send_replace(Some((ProcessEnd::Completed, Some(0))));
    eventually!(!h.engine.live().commands.contains_key(&run.bash));
    let ids = std::slice::from_ref(&run.bash);
    h.engine.discard_commands(ids).await.unwrap();
    assert!(h.fakes.knobs().reattached.is_empty());
    let id = run.bash.clone();
    h.engine
        .unit(move |unit| {
            let mut row = crate::store::async_bash::get(unit.db, &id)?.unwrap();
            row.status = AsyncBashStatus::Running;
            row.exit_code = None;
            row.finished_at = None;
            Ok(crate::store::async_bash::update(unit.db, &row)?)
        })
        .await
        .unwrap();
    h.engine.discard_commands(ids).await.unwrap();
    assert_eq!(h.fakes.knobs().reattached, ["old-ref"]);
    assert_eq!(row(&h, &run).await.status, AsyncBashStatus::Running);
}

#[tokio::test]
async fn each_action_takes_exactly_its_arguments() {
    let h = Harness::new().await;
    let run = adopted(&h, b"hello").await;
    let id = run.bash.clone();
    let tool = |args: Value| {
        let conversation = run.conversation.clone();
        let engine = h.engine.clone();
        async move {
            let args: Map<String, Value> = args.as_object().cloned().unwrap();
            engine.async_bash_tool(&conversation, &args).await
        }
    };
    let list = tool(json!({ "action": "list" })).await.unwrap();
    let rest = list.strip_prefix(&format!("{id} running ")).unwrap();
    assert!(rest.ends_with("s echo hello"), "{list}");
    tool(json!({ "action": "list", "all": true }))
        .await
        .unwrap();
    tool(json!({ "action": "logs", "id": id, "offset": 0, "limit": 500 }))
        .await
        .unwrap();
    for args in [
        json!({ "action": "wait" }),
        json!({ "action": "logs" }),
        json!({ "action": "logs", "id": id, "offset": -1 }),
        json!({ "action": "logs", "id": id, "limit": 501 }),
        json!({ "action": "stop", "id": id, "limit": 1 }),
        json!({ "action": "list", "id": id }),
    ] {
        assert!(tool(args.clone()).await.is_err(), "{args}");
    }
    let foreign = tool(json!({ "action": "logs", "id": "foreign" }))
        .await
        .unwrap_err();
    assert!(foreign.message.contains("Owned async bash"));
    tool(json!({ "action": "stop", "id": id })).await.unwrap();
    assert_eq!(row(&h, &run).await.status, AsyncBashStatus::Cancelled);
}
