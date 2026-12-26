//! Background commands: adoption, watching, recovery, cancellation and the one notice each
//! of them gives its conversation.

use nerve_compat::json::WholeNumber as _;
use crate::assets::{NewAsset, TextPage};
use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::inputs::Notice;
use crate::ports::{BackgroundProcess, LinePage, ProcessEnd, ProcessOutputInput};
use crate::store;
use crate::unit::Unit;
use nerve_compat::{text, utf16};
use nerve_contracts::{Asset, AssetCategory, AsyncBash, AsyncBashStatus, SystemNotice};
use serde_json::{Map, Value, json};
use std::path::{Component, Path};
use std::sync::Arc;

const MAX_LOG_PAGE: u64 = 65_536;

/// How a command ended, in the vocabulary of task notices.
#[derive(Debug, Clone, Copy)]
struct End {
    status: AsyncBashStatus,
    exit_code: Option<i64>,
}

impl End {
    fn of(status: AsyncBashStatus) -> End {
        End {
            status,
            exit_code: None,
        }
    }

    /// The table keeps its historical `lost`; notices call it `interrupted`.
    fn outcome(&self) -> &'static str {
        match self.status {
            AsyncBashStatus::Completed => "completed",
            AsyncBashStatus::Failed => "failed",
            AsyncBashStatus::TimedOut => "timed_out",
            AsyncBashStatus::Cancelled => "cancelled",
            AsyncBashStatus::Running | AsyncBashStatus::Lost => "interrupted",
        }
    }
}

fn status_text(status: AsyncBashStatus) -> Result<String> {
    store::text_of(&status)
}

fn output_asset(assets: &[Asset]) -> Option<&Asset> {
    assets
        .iter()
        .find(|asset| asset.logical_path.ends_with("/output.txt"))
}

fn owned_assets(
    db: &nerve_storage::db::rusqlite::Connection,
    row: &AsyncBash,
) -> Result<Vec<Asset>> {
    Ok(store::assets::list(db, &row.conversation_id)?
        .into_iter()
        .filter(|asset| asset.async_bash_id.as_deref() == Some(&row.id))
        .collect())
}

impl Unit<'_> {
    pub(crate) fn commands_changed(&mut self, conversation_id: &str) -> Result<()> {
        let async_bash = store::async_bash::list(self.db, conversation_id)?;
        self.publish(Change::AsyncBashChanged {
            conversation_id: conversation_id.to_owned(),
            async_bash,
        });
        self.publish_summary(conversation_id);
        Ok(())
    }
}

impl Engine {
    async fn command(&self, id: &str) -> Result<Option<AsyncBash>> {
        let id = id.to_owned();
        self.read_db(move |db| store::async_bash::get(db, &id))
            .await
    }

    async fn command_output(
        &self,
        row: &AsyncBash,
        page: Option<LinePage>,
        status: AsyncBashStatus,
        exit_code: Option<i64>,
    ) -> Result<(String, Vec<String>)> {
        let key = row.clone();
        let assets = self.read_db(move |db| owned_assets(db, &key)).await?;
        let output_file = match output_asset(&assets) {
            Some(asset) => Some(self.asset_path(&asset.logical_path)?),
            None => None,
        };
        let output = self
            .ports()
            .catalog
            .process_output(ProcessOutputInput {
                output_file,
                status: status_text(status)?,
                exit_code,
                page,
            })
            .await?;
        Ok((output, assets.into_iter().map(|asset| asset.id).collect()))
    }

    /// Stores the terminal state and its notice in one step. A command settles once.
    async fn settle_command(&self, id: &str, end: End) -> Result<()> {
        if self.live().discarded_commands.contains(id) {
            return Ok(());
        }
        let Some(row) = self.command(id).await? else {
            return Ok(());
        };
        // Like the reference, a second settlement still publishes what is stored.
        if row.status != AsyncBashStatus::Running {
            return self
                .unit(move |unit| unit.commands_changed(&row.conversation_id))
                .await;
        }
        let (output, asset_ids) = self
            .command_output(&row, None, end.status, end.exit_code)
            .await?;
        let text = format!("{}\n{output}", row.command);
        let now = self.now();
        let notice_id = self.new_id("input");
        let id = id.to_owned();
        self.unit(move |unit| {
            if unit.engine.live().discarded_commands.contains(&id) {
                return Ok(());
            }
            let Some(mut row) = store::async_bash::get(unit.db, &id)? else {
                return Ok(());
            };
            if row.status != AsyncBashStatus::Running {
                return unit.commands_changed(&row.conversation_id);
            }
            row.status = end.status;
            row.exit_code = end.exit_code;
            row.finished_at = Some(now);
            store::async_bash::update(unit.db, &row)?;
            let content: SystemNotice = serde_json::from_value(json!({
                "subtype": "task_result",
                "producer": row.id,
                "task": { "kind": "bash", "id": row.id, "exitCode": end.exit_code },
                "outcome": end.outcome(),
                "text": text,
                "assetIds": asset_ids,
            }))?;
            // A notice that cannot be queued aborts the job: no task ends silently.
            unit.enqueue_notice(Notice {
                conversation_id: row.conversation_id.clone(),
                input_id: notice_id,
                content,
                wake_when_idle: true,
            })?;
            unit.commands_changed(&row.conversation_id)
        })
        .await
    }

    fn watch_command(&self, id: &str, process: Arc<dyn BackgroundProcess>) {
        {
            let mut live = self.live();
            if live.commands.contains_key(id) {
                return;
            }
            live.commands.insert(id.to_owned(), process.clone());
        }
        let engine = self.clone();
        let id = id.to_owned();
        // Not tracked: shutdown cancels the commands and settles them itself.
        self.spawn_untracked(async move {
            let end = match process.wait().await {
                Ok(exit) => End {
                    status: match exit.status {
                        ProcessEnd::Completed => AsyncBashStatus::Completed,
                        ProcessEnd::Failed => AsyncBashStatus::Failed,
                        ProcessEnd::TimedOut => AsyncBashStatus::TimedOut,
                        ProcessEnd::Cancelled => AsyncBashStatus::Cancelled,
                    },
                    exit_code: exit.exit_code,
                },
                Err(_) => End::of(AsyncBashStatus::Lost),
            };
            if let Err(error) = engine.settle_command(&id, end).await {
                tracing::error!(bash_id = %id, %error, "could not settle a background command");
            }
            engine.live().commands.remove(&id);
        });
    }

    /// The live handle, or a reattached one. Work that cannot be verified has none.
    async fn command_process(&self, row: &AsyncBash) -> Option<Arc<dyn BackgroundProcess>> {
        if let Some(process) = self.live().commands.get(&row.id) {
            return Some(process.clone());
        }
        let reference = row.process_ref.as_deref()?;
        self.ports().processes.reattach(reference).await.ok()?
    }

    /// Records a process a tool call left running and watches it.
    pub(crate) async fn adopt_command(
        &self,
        conversation_id: &str,
        tool_call_id: &str,
        command: String,
        cwd: String,
        process: Arc<dyn BackgroundProcess>,
    ) -> Result<String> {
        let row: AsyncBash = serde_json::from_value(json!({
            "id": self.new_id("bash"),
            "conversationId": conversation_id,
            "toolCallId": tool_call_id,
            "command": command,
            "workingDirectory": cwd,
            "processRef": process.process_ref(),
            "status": "running",
            "exitCode": Value::Null,
            "startedAt": self.now(),
            "finishedAt": Value::Null,
        }))?;
        let inserted = row.clone();
        let existing = self
            .unit(move |unit| {
                let existing = store::async_bash::list(unit.db, &inserted.conversation_id)?
                    .into_iter()
                    .find(|row| row.tool_call_id == inserted.tool_call_id);
                if let Some(existing) = existing {
                    if existing.command != inserted.command
                        || existing.working_directory != inserted.working_directory
                        || existing.process_ref != inserted.process_ref
                    {
                        return Err(Error::conflict(
                            "Tool call already promoted with different process details",
                        ));
                    }
                    return Ok(Some(existing.id));
                }
                store::async_bash::insert(unit.db, &inserted)?;
                Ok(None)
            })
            .await?;
        if let Some(existing) = existing {
            return Ok(existing);
        }
        let registered = self.register_output(&row, process.output_file()).await;
        let conversation = row.conversation_id.clone();
        self.unit(move |unit| unit.commands_changed(&conversation))
            .await?;
        self.watch_command(&row.id, process);
        registered.map(|()| row.id)
    }

    /// Keeps the process's open output file in place as the command's asset.
    async fn register_output(&self, row: &AsyncBash, file: &Path) -> Result<()> {
        let relative = file
            .strip_prefix(self.data_dir())
            .map_err(|_| Error::invalid("Invalid managed asset path"))?;
        let parts: Vec<String> = relative
            .components()
            .map(|part| match part {
                Component::Normal(part) => Ok(part.to_string_lossy().into_owned()),
                _ => Err(Error::invalid("Invalid managed asset path")),
            })
            .collect::<Result<_>>()?;
        let logical_path = parts.join("/");
        let key = row.clone();
        let wanted = logical_path.clone();
        let existing = self
            .read_db(move |db| {
                Ok(store::assets::list(db, &key.conversation_id)?
                    .into_iter()
                    .find(|asset| asset.logical_path == wanted))
            })
            .await?;
        let mut asset = match existing {
            Some(asset) => asset,
            None => {
                self.register_asset(NewAsset {
                    conversation_id: row.conversation_id.clone(),
                    tool_call_id: Some(row.tool_call_id.clone()),
                    async_bash_id: None,
                    category: AssetCategory::BashOutput,
                    logical_path,
                    media_type: Some("text/plain".into()),
                })
                .await?
            }
        };
        asset.async_bash_id = Some(row.id.clone());
        self.unit(move |unit| store::assets::update(unit.db, &asset))
            .await
    }

    /// `asyncBash.cancel`.
    pub async fn cancel_command(&self, bash_id: &str) -> Result<()> {
        let Some(row) = self.command(bash_id).await? else {
            return Ok(());
        };
        if row.status != AsyncBashStatus::Running {
            return Ok(());
        }
        let Some(process) = self.command_process(&row).await else {
            return self
                .settle_command(bash_id, End::of(AsyncBashStatus::Lost))
                .await;
        };
        process.cancel().await?;
        self.settle_command(bash_id, End::of(AsyncBashStatus::Cancelled))
            .await
    }

    async fn running_commands(&self, conversation_id: Option<&str>) -> Result<Vec<String>> {
        let id = conversation_id.map(str::to_owned);
        self.read_db(move |db| {
            let mut statement = db.prepare_cached(
                "SELECT id FROM async_bash WHERE status = 'running' AND (?1 IS NULL OR conversation_id = ?1) ORDER BY started_at, id",
            )?;
            let ids = statement
                .query_map([id], |row| row.get(0))?
                .collect::<std::result::Result<Vec<String>, _>>()?;
            Ok(ids)
        })
        .await
    }

    pub(crate) async fn cancel_commands(&self, conversation_ids: &[String]) -> Result<()> {
        for conversation_id in conversation_ids {
            for id in self.running_commands(Some(conversation_id)).await? {
                self.cancel_command(&id).await?;
            }
        }
        Ok(())
    }

    pub(crate) async fn cancel_all_commands(&self) -> Result<()> {
        for id in self.running_commands(None).await? {
            self.cancel_command(&id).await?;
        }
        Ok(())
    }

    /// Cancels and forgets the commands of conversations that are going away.
    pub(crate) async fn discard_commands(&self, ids: &[String]) -> Result<()> {
        self.live().discarded_commands.extend(ids.iter().cloned());
        let mut result = Ok(());
        for id in ids {
            let row = match self.command(id).await {
                Ok(row) => row,
                Err(error) => {
                    result = Err(error);
                    continue;
                }
            };
            let Some(row) = row else { continue };
            let process = match row.status {
                AsyncBashStatus::Running => self.command_process(&row).await,
                _ => self.live().commands.get(id).cloned(),
            };
            if let Some(process) = process
                && let Err(error) = process.cancel().await
            {
                result = Err(error.into());
            }
        }
        let mut live = self.live();
        for id in ids {
            live.discarded_commands.remove(id);
            live.commands.remove(id);
        }
        result
    }

    /// Reattaches to the running commands of a conversation, or records them as lost.
    pub(crate) async fn recover_commands(&self, conversation_id: &str) -> Result<()> {
        for id in self.running_commands(Some(conversation_id)).await? {
            if self.live().commands.contains_key(&id) {
                continue;
            }
            let Some(row) = self.command(&id).await? else {
                continue;
            };
            match self.command_process(&row).await {
                Some(process) => self.watch_command(&id, process),
                None => {
                    self.settle_command(&id, End::of(AsyncBashStatus::Lost))
                        .await?;
                }
            }
        }
        Ok(())
    }

    pub(crate) async fn has_recoverable_commands(&self, conversation_id: &str) -> Result<bool> {
        Ok(!self
            .running_commands(Some(conversation_id))
            .await?
            .is_empty())
    }

    async fn owned_command(&self, conversation_id: &str, bash_id: &str) -> Result<AsyncBash> {
        self.command(bash_id)
            .await?
            .filter(|row| row.conversation_id == conversation_id)
            .ok_or_else(|| Error::not_found("Async bash not found"))
    }

    /// `asyncBash.logs`: a bounded page of the capture file.
    pub async fn command_log_page(
        &self,
        conversation_id: &str,
        bash_id: &str,
        offset: Option<u64>,
        limit: Option<u64>,
    ) -> Result<(AsyncBash, TextPage)> {
        let limit = limit.unwrap_or(MAX_LOG_PAGE);
        let row = self.owned_command(conversation_id, bash_id).await?;
        let key = row.clone();
        let assets = self.read_db(move |db| owned_assets(db, &key)).await?;
        let captures: Vec<Asset> = assets
            .into_iter()
            .filter(|asset| asset.category == AssetCategory::BashOutput)
            .collect();
        let page = match output_asset(&captures) {
            Some(asset) => self.read_asset_page(&asset.id, offset, limit).await?,
            None => TextPage::default(),
        };
        Ok((row, page))
    }

    /// The `async_bash` tool.
    pub(crate) async fn async_bash_tool(
        &self,
        conversation_id: &str,
        args: &Map<String, Value>,
    ) -> Result<String> {
        validate_arguments(args)?;
        let key = conversation_id.to_owned();
        let rows = self
            .read_db(move |db| store::async_bash::list(db, &key))
            .await?;
        if args["action"] == "list" {
            let all = args.get("all") == Some(&Value::Bool(true));
            let now = self.now_ms();
            let lines = rows
                .iter()
                .filter(|row| all || row.status == AsyncBashStatus::Running)
                .map(|row| list_line(row, now))
                .collect::<Result<Vec<_>>>()?;
            return Ok(if lines.is_empty() {
                "No running async bash.".into()
            } else {
                lines.join("\n")
            });
        }
        let row = rows
            .into_iter()
            .find(|row| args["id"] == row.id.as_str())
            .ok_or_else(|| Error::not_found("Owned async bash not found"))?;
        if args["action"] == "logs" {
            let page = LinePage {
                offset: args.get("offset").and_then(Value::whole_u64),
                limit: args.get("limit").and_then(Value::whole_u64),
            };
            let (text, _) = self
                .command_output(&row, Some(page), row.status, row.exit_code)
                .await?;
            return Ok(text);
        }
        self.cancel_command(&row.id).await?;
        let status = match self.command(&row.id).await? {
            Some(row) => status_text(row.status)?,
            None => "cancelled".into(),
        };
        Ok(format!("{} {status}", row.id))
    }
}

/// Milliseconds of a stored timestamp.
pub(crate) fn millis(timestamp: &str) -> i64 {
    match nerve_compat::date::parse(timestamp) {
        Some(nerve_compat::date::Parsed::Utc(ms) | nerve_compat::date::Parsed::Local(ms)) => ms,
        None => 0,
    }
}

/// `text.replace(/\s+/g, " ")`.
pub(crate) fn collapse_space(value: &str) -> String {
    let mut flat = String::with_capacity(value.len());
    let mut space = false;
    for c in value.chars() {
        if text::is_whitespace(c) {
            space = true;
            continue;
        }
        if std::mem::take(&mut space) {
            flat.push(' ');
        }
        flat.push(c);
    }
    if space {
        flat.push(' ');
    }
    flat
}

fn list_line(row: &AsyncBash, now: i64) -> Result<String> {
    let end = row.finished_at.as_deref().map_or(now, millis);
    let seconds = ((end - millis(&row.started_at)) as f64 / 1000.0)
        .round()
        .max(0.0);
    let command = utf16::slice(&collapse_space(&row.command), 0, Some(80));
    let exit = row
        .exit_code
        .map(|code| format!(" exit {code}"))
        .unwrap_or_default();
    Ok(format!(
        "{} {}{exit} {seconds}s {command}",
        row.id,
        status_text(row.status)?
    ))
}

fn validate_arguments(args: &Map<String, Value>) -> Result<()> {
    let action = args.get("action").and_then(Value::as_str);
    let allowed: &[&str] = match action {
        Some("list") => &["action", "all"],
        Some("logs") => &["action", "id", "offset", "limit"],
        Some("stop") => &["action", "id"],
        _ => &[],
    };
    if allowed.is_empty() || args.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::invalid("Invalid async_bash action or arguments"));
    }
    let id = args.get("id").and_then(Value::as_str);
    if action != Some("list") && id.is_none_or(str::is_empty) {
        return Err(Error::invalid("A bash ID is required"));
    }
    if args.get("all").is_some_and(|all| !all.is_boolean()) {
        return Err(Error::invalid("Invalid all flag"));
    }
    let integer = |value: &Value| value.as_f64().filter(|value| value.fract() == 0.0);
    if let Some(offset) = args.get("offset")
        && integer(offset).is_none_or(|offset| offset < 0.0)
    {
        return Err(Error::invalid("Invalid line offset"));
    }
    if let Some(limit) = args.get("limit")
        && integer(limit).is_none_or(|limit| !(1.0..=500.0).contains(&limit))
    {
        return Err(Error::invalid("Invalid line limit"));
    }
    Ok(())
}
