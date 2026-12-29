//! Check-ins: an agent that waits for background work hears of it when it ends. When it takes
//! unusually long, the agent is woken to look at it, because work that is stuck never ends.
//! Nothing is stopped here; the agent decides. State is in memory only, because commands do
//! not outlive the engine.

use crate::background::millis;
use crate::delegation::{duration, one_line, running_commands};
use crate::engine::Engine;
use crate::error::Result;
use crate::inputs::Notice;
use crate::ports::CheckInTimes;
use crate::status::open_execution_of;
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{AsyncBash, SystemNotice, ToolCallOrigin};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOOK_EVERY: Duration = Duration::from_secs(30);
/// Looks further apart than this mean that the computer slept.
const ASLEEP_MS: i64 = 3 * 60_000;
/// How long a conversation is left alone after a turn, unless the first check-in is sooner.
const IDLE: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reason {
    /// A command runs long.
    Command,
    /// A sub-agent completes no step.
    Silent,
    /// A sub-agent runs long.
    Run,
}

/// A command or sub-agent, and why it is overdue.
type Key = (String, Reason);

/// The check-ins sent for one start. Another start counts from the beginning.
#[derive(Debug, Clone, Copy)]
struct Sent {
    start: i64,
    count: u32,
    last: i64,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Watch {
    last_look: Option<i64>,
    /// Time before this does not count.
    awake_since: i64,
    sent: BTreeMap<Key, Sent>,
    /// Commands nobody waits for.
    ignored: BTreeSet<String>,
}

impl Watch {
    fn look(&mut self, now: i64) {
        let awake = self
            .last_look
            .is_some_and(|last| (0..=ASLEEP_MS).contains(&(now - last)));
        if !awake {
            self.awake_since = now;
        }
        self.last_look = Some(now);
    }

    /// Whether the wait is over. It doubles with every check-in.
    fn is_due(&self, key: &Key, start: i64, first: Duration, now: i64) -> bool {
        let (count, last) = match self.sent.get(key) {
            Some(sent) if sent.start == start => (sent.count, sent.last),
            _ => (0, start),
        };
        let wait = (first.as_millis() as i64).saturating_mul(1 << count.min(20));
        now - last.max(self.awake_since) >= wait
    }

    fn record(&mut self, key: Key, start: i64, now: i64) {
        let count = match self.sent.get(&key) {
            Some(sent) if sent.start == start => sent.count + 1,
            _ => 1,
        };
        let last = now;
        self.sent.insert(key, Sent { start, count, last });
    }
}

/// What one conversation was told.
#[derive(Default)]
struct Told {
    sent: Vec<(Key, i64)>,
    ignored: Vec<String>,
}

impl Engine {
    /// Starts looking for overdue work. Call once, after [`Engine::start`].
    pub fn watch_background_work(&self) {
        self.every(LOOK_EVERY, Watch::default(), |engine, watch| async move {
            let now = engine.now_ms();
            engine.check_in(watch, now).await
        });
    }

    /// One look at all background work.
    pub(crate) async fn check_in(&self, mut watch: Watch, now: i64) -> Watch {
        let Some(times) = self.ports().check_ins.check_in_times() else {
            return Watch::default();
        };
        watch.look(now);
        {
            let live = self.live();
            let running =
                |id: &String| live.commands.contains_key(id) || live.slots.contains_key(id);
            watch.sent.retain(|(id, _), _| running(id));
            watch.ignored.retain(running);
            if live.commands.is_empty() && live.slots.is_empty() {
                return watch;
            }
        }
        let leads = match self
            .read_db(store::conversations::with_background_work)
            .await
        {
            Ok(leads) => leads,
            Err(error) => {
                tracing::warn!(%error, "could not look for overdue background work");
                return watch;
            }
        };
        for lead in leads {
            let (id, seen) = (lead.clone(), watch.clone());
            let told = self
                .unit(move |unit| unit.check_in(&id, &seen, times, now))
                .await;
            match told {
                Ok(told) => {
                    for (key, start) in told.sent {
                        watch.record(key, start, now);
                    }
                    watch.ignored.extend(told.ignored);
                }
                Err(error) => {
                    tracing::warn!(conversation_id = %lead, %error, "could not check in");
                }
            }
        }
        watch
    }
}

impl Unit<'_> {
    /// Asks an idle conversation to check on its overdue work, all in one notice.
    fn check_in(&mut self, id: &str, watch: &Watch, times: CheckInTimes, now: i64) -> Result<Told> {
        let mut told = Told::default();
        let Some(idle_since) = self.waiting_since(id)? else {
            return Ok(told);
        };
        let idle = now - idle_since.max(watch.awake_since);
        let is_due = |key: &Key, start: i64, first: Duration| {
            idle >= first.min(IDLE).as_millis() as i64 && watch.is_due(key, start, first, now)
        };
        let mut lines = Vec::new();
        for row in running_commands(self.db, id)? {
            let key = (row.id.clone(), Reason::Command);
            let start = millis(&row.started_at);
            if watch.ignored.contains(&row.id) || !is_due(&key, start, times.command) {
                continue;
            }
            if !self.is_waited_for(&row)? {
                told.ignored.push(row.id);
                continue;
            }
            lines.push(format!(
                "- Command {} \"{}\": running {}, {}",
                row.id,
                one_line(&row.command, 80),
                duration(now - start),
                self.last_output(&row.id, now),
            ));
            told.sent.push((key, start));
        }
        for (child, name) in store::conversations::running_children(self.db, id)? {
            let latest = store::events::latest_execution(self.db, &child)?;
            // Another prompt starts a new assignment, also in a running execution.
            let (Some(_), Some(prompted), Some(step)) = (
                open_execution_of(latest.as_ref()),
                store::events::last_prompt_at(self.db, &child)?,
                store::events::last_step_at(self.db, &child)?,
            ) else {
                continue;
            };
            let (prompted, step) = (millis(&prompted), millis(&step));
            let before = told.sent.len();
            for (reason, start, first) in [
                (Reason::Silent, step, times.subagent_silent),
                (Reason::Run, prompted, times.subagent_run),
            ] {
                let key = (child.clone(), reason);
                if is_due(&key, start, first) {
                    told.sent.push((key, start));
                }
            }
            if told.sent.len() > before {
                lines.push(format!(
                    "- Sub-agent \"{name}\": running {}, last step {} ago",
                    duration(now - prompted),
                    duration(now - step),
                ));
            }
        }
        if !lines.is_empty() {
            // The client reads these lines for its card (`transcript/notice/check_in.rs`).
            let text = format!(
                "Check whether this background work is still making progress:\n{}",
                lines.join("\n")
            );
            self.enqueue_notice(Notice {
                conversation_id: id.to_owned(),
                input_id: self.engine.new_id("input"),
                content: SystemNotice::Notification {
                    producer: "background-check-in".into(),
                    text,
                },
                wake_when_idle: true,
            })?;
        }
        Ok(told)
    }

    /// Since when the agent has done nothing but wait. `None` when it works, was stopped or
    /// has something else to go on with.
    fn waiting_since(&mut self, id: &str) -> Result<Option<i64>> {
        if self.processing(id) || self.is_stopping(id) || self.engine.is_creating(id) {
            return Ok(None);
        }
        let Some(conversation) = store::conversations::get(self.db, id)? else {
            return Ok(None);
        };
        if conversation.paused
            || store::tool_calls::count(self.db, id)? != 0
            || !store::inputs::list(self.db, id)?.is_empty()
        {
            return Ok(None);
        }
        let latest = store::events::latest_execution(self.db, id)?;
        Ok(latest
            .filter(|event| open_execution_of(Some(event)).is_none())
            .map(|event| millis(&event.created_at)))
    }

    /// Not for a command the user started, nor for one started with `ready`: that is a server,
    /// meant to keep running.
    fn is_waited_for(&self, row: &AsyncBash) -> Result<bool> {
        let id = &row.tool_call_id;
        if let Some(open) = store::tool_calls::get(self.db, id)? {
            return Ok(open.origin != ToolCallOrigin::User && !open.arguments.contains_key("ready"));
        }
        let response = store::events::tool_response(self.db, &row.conversation_id, id)?;
        Ok(response.is_none_or(|event| {
            event.text("origin") != Some("user")
                && event.payload["arguments"].get("ready").is_none()
        }))
    }

    fn last_output(&self, id: &str, now: i64) -> String {
        let process = self.engine.live().commands.get(id).cloned();
        let written = process
            .and_then(|process| std::fs::metadata(process.output_file()).ok())
            .filter(|file| file.len() > 0)
            .and_then(|file| file.modified().ok())
            .and_then(|at: SystemTime| at.duration_since(UNIX_EPOCH).ok());
        match written {
            Some(at) => format!("last output {} ago", duration(now - at.as_millis() as i64)),
            None => "no output yet".into(),
        }
    }
}

#[cfg(test)]
#[path = "tests/check_ins.rs"]
mod tests;
