//! Seeded random order: prompts, stops, approvals, model answers, process exits, kills and
//! restarts, sub-agents, permission-rule changes, blocked configuration, compaction and
//! forks, with the order of database jobs chosen by the seed. `NERVE_SIM_SEEDS=2000` runs
//! more of them and `NERVE_SIM_SEED=17` repeats one.

use super::fakes::{Fakes, text, tool_call};
use crate::ports::CreateConversation;
use crate::{Clock, Engine, IdSource, NewProject, Options};
use nerve_storage::db::rusqlite::Connection;
use nerve_storage::db::{Db, JobGate};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;

const CONVERSATION: &str = "conv_00000000000000000000000001";
const STEPS: usize = 250;

/// The conversation and its sub-agents; forks hold copies of their history.
const FAMILY: &str = "WITH RECURSIVE family(id) AS (\
    SELECT 'conv_00000000000000000000000001' UNION \
    SELECT c.id FROM conversation c JOIN family f ON c.parent_conversation_id = f.id)";

/// Ids and time that repeat with the seed.
#[derive(Default)]
struct Counter(AtomicU64);

impl IdSource for Counter {
    fn create(&self, prefix: &str) -> String {
        format!(
            "{prefix}_{:026}",
            self.0.fetch_add(1, Ordering::SeqCst) + 100
        )
    }
}

impl Clock for Counter {
    fn now_ms(&self) -> i64 {
        1_800_000_000_000 + self.0.fetch_add(1, Ordering::SeqCst) as i64
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % limit
    }
}

struct World {
    data_dir: PathBuf,
    fakes: Arc<Fakes>,
    rng: Rng,
    seed: u64,
    /// Inputs whose submission succeeded, or was cut off by a kill (`false`).
    inputs: BTreeMap<String, bool>,
    calls: usize,
    /// The dispatch count a finished Stop allows until the user acts again.
    stopped_at: Option<usize>,
    /// Input was submitted around the last Stop, so it may start a run after it.
    input_since_stop: bool,
    clock: Arc<Counter>,
    ids: Arc<Counter>,
}

/// One life of the server.
struct Life {
    engine: Engine,
    gate: JobGate,
    submits: Vec<(String, JoinHandle<bool>)>,
    stops: Vec<JoinHandle<()>>,
    others: Vec<JoinHandle<()>>,
}

/// Lets every task run until all wait for the database, the model or a process.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(1)).await;
}

impl Life {
    fn release(&self, rng: &mut Rng) -> bool {
        let pending = self.gate.pending();
        if pending.is_empty() {
            return false;
        }
        self.gate.release(pending[rng.below(pending.len())].id)
    }

    async fn drive<T: Send + 'static>(
        &self,
        world: &mut World,
        work: impl Future<Output = T> + Send + 'static,
    ) -> T {
        let task = tokio::spawn(work);
        for _ in 0..10_000 {
            settle().await;
            if task.is_finished() {
                return task.await.unwrap();
            }
            self.release(&mut world.rng);
        }
        panic!("seed {}: an operation does not finish", world.seed);
    }

    async fn reap(&mut self, world: &mut World) {
        let mut running = Vec::new();
        for (input, task) in self.submits.drain(..) {
            if !task.is_finished() {
                running.push((input, task));
            } else if task.await.unwrap() {
                world.inputs.insert(input, true);
            } else {
                world.inputs.remove(&input);
            }
        }
        self.submits = running;
        let before = self.stops.len();
        self.stops.retain(|task| !task.is_finished());
        if self.stops.len() < before && self.stops.is_empty() && !world.input_since_stop {
            world
                .stopped_at
                .get_or_insert(world.fakes.dispatched.load(Ordering::SeqCst));
        }
    }
}

impl World {
    fn reader(&self) -> Connection {
        Connection::open(self.data_dir.join("nerve.sqlite")).unwrap()
    }

    fn rows(&self, sql: &str) -> Vec<String> {
        let connection = self.reader();
        let mut statement = connection.prepare(sql).unwrap();
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn answer(&mut self) -> Value {
        self.calls += 1;
        let id = format!("call{}", self.calls);
        match self.rng.below(7) {
            0 | 1 => text("done"),
            // A checkpoint a compaction accepts.
            6 => {
                let summary: String = crate::compaction::summary::REQUIRED_HEADINGS
                    .iter()
                    .map(|heading| format!("## {heading}\nx\n"))
                    .collect();
                text(&summary)
            }
            2 => tool_call(
                &id,
                "echo",
                json!({ "background": true, "command": "serve" }),
            ),
            3 => {
                let name = ["Scout", "Second"][self.rng.below(2)];
                let assignment = json!({ "name": name, "profile": "explore", "prompt": "look" });
                tool_call(
                    &id,
                    "subagent_prompt",
                    json!({ "assignments": [assignment] }),
                )
            }
            _ => tool_call(&id, "echo", json!({ "text": "hello" })),
        }
    }

    fn resolve(&mut self, life: &mut Life) {
        let waiting =
            self.rows("SELECT id FROM tool_call WHERE state = 'awaiting_approval' ORDER BY id");
        if waiting.is_empty() {
            return;
        }
        let call = waiting[self.rng.below(waiting.len())].clone();
        let decision = if self.rng.below(4) == 0 {
            "deny"
        } else {
            "approve"
        };
        let params = serde_json::from_value(json!({
            "toolCallId": call,
            "resolutionRequestId": format!("{call}-{decision}"),
            "resolution": { "kind": "approval", "decision": decision },
        }))
        .unwrap();
        let engine = life.engine.clone();
        // It may lose against a stop or another resolution.
        life.others.push(tokio::spawn(async move {
            let _ = engine.resolve_interaction(params).await;
        }));
    }

    fn change_policy(&mut self) {
        let decision = [None, Some("allow"), Some("approval"), Some("deny")][self.rng.below(4)];
        let mut knobs = self.fakes.knobs();
        match decision {
            Some(decision) => knobs.policy.insert("echo".into(), decision),
            None => knobs.policy.remove("echo"),
        };
    }

    /// Compacts, or takes a queued request back.
    fn compaction(&mut self, life: &mut Life) {
        let engine = life.engine.clone();
        if self.rng.below(3) == 0 {
            engine.cancel_compaction(CONVERSATION);
            return;
        }
        // It may be refused while another one runs.
        life.others.push(tokio::spawn(async move {
            let _ = engine.compact(CONVERSATION).await;
        }));
    }

    fn fork(&mut self, life: &mut Life) {
        let events = self.rows(
            "SELECT id FROM conversation_event WHERE conversation_id = \
             'conv_00000000000000000000000001' AND event_type <> 'system_event' \
             ORDER BY sequence",
        );
        if events.is_empty() {
            return;
        }
        let event = events[self.rng.below(events.len())].clone();
        let engine = life.engine.clone();
        // It is refused at some events and while the conversation works.
        life.others.push(tokio::spawn(async move {
            let _ = engine.fork(CONVERSATION, &event).await;
        }));
    }

    fn retry_blocked(life: &mut Life) {
        let engine = life.engine.clone();
        life.others.push(tokio::spawn(async move {
            let _ = engine.retry_configuration_blocked(None).await;
        }));
    }

    async fn birth(&mut self) -> Life {
        let (db, gate) = Db::open_gated(
            self.data_dir.join("nerve.sqlite"),
            Arc::new(|error| panic!("{error}")),
        )
        .unwrap();
        let engine = Engine::new(Options {
            db,
            clock: self.clock.clone(),
            ids: self.ids.clone(),
            data_dir: self.data_dir.clone(),
            inline_files: true,
            limits: crate::Limits {
                model_runs: 10,
                parallel_tools: 4,
            },
        });
        self.fakes.bind(&engine);
        let life = Life {
            engine: engine.clone(),
            gate,
            submits: Vec::new(),
            stops: Vec::new(),
            others: Vec::new(),
        };
        life.drive(self, async move { engine.start().await.unwrap() })
            .await;
        life
    }

    async fn create(&mut self, life: &Life) {
        let engine = life.engine.clone();
        life.drive(self, async move {
            let project = engine
                .create_project(NewProject {
                    id: None,
                    name: "project".into(),
                    directory: "/work".into(),
                })
                .await
                .unwrap();
            engine
                .create_conversation(CreateConversation {
                    id: Some(CONVERSATION.into()),
                    project_id: project.id,
                    ..CreateConversation::default()
                })
                .await
                .unwrap();
        })
        .await;
    }

    /// Random actions; returns when the seed kills the server or the steps are used up.
    async fn act(&mut self, life: &mut Life, steps: &mut usize) {
        while *steps > 0 {
            *steps -= 1;
            settle().await;
            life.reap(self).await;
            if let Some(allowed) = self.stopped_at {
                let dispatched = self.fakes.dispatched.load(Ordering::SeqCst);
                if dispatched != allowed {
                    self.dump();
                }
                assert_eq!(dispatched, allowed, "seed {}: a tool after Stop", self.seed);
            }
            match self.rng.below(112) {
                0..=64 => {
                    life.release(&mut self.rng);
                }
                65..=72 => {
                    let input = format!("input{}", self.inputs.len() + self.calls);
                    self.calls += 1;
                    self.stopped_at = None;
                    self.input_since_stop = true;
                    self.inputs.insert(input.clone(), false);
                    // Some seeds fill the context, so compaction has work.
                    let words = if self.seed.is_multiple_of(5) {
                        "history ".repeat(6_000)
                    } else {
                        "go".to_owned()
                    };
                    let params = serde_json::from_value(json!({
                        "conversationId": CONVERSATION,
                        "inputId": input,
                        "text": words,
                        "source": "user",
                    }))
                    .unwrap();
                    let engine = life.engine.clone();
                    let task =
                        tokio::spawn(async move { engine.submit_input(params).await.is_ok() });
                    life.submits.push((input, task));
                }
                73..=75 => {
                    self.input_since_stop = !life.submits.is_empty();
                    self.stopped_at = None;
                    let engine = life.engine.clone();
                    life.stops.push(tokio::spawn(async move {
                        engine.stop(CONVERSATION).await.unwrap();
                    }));
                }
                76..=83 => self.resolve(life),
                84..=93 => {
                    if self.fakes.responses.lock().unwrap().is_empty() {
                        let answer = self.answer();
                        self.fakes.respond(answer);
                    }
                }
                94..=97 => {
                    self.fakes.exit.send_replace(Some(0));
                    settle().await;
                    self.fakes.exit.send_replace(None);
                }
                98..=99 => return,
                100..=102 => self.change_policy(),
                103..=104 => {
                    let blocked = !self.fakes.knobs().blocked;
                    self.fakes.knobs().blocked = blocked;
                    if !blocked {
                        Self::retry_blocked(life);
                    }
                }
                105..=108 => self.compaction(life),
                _ => self.fork(life),
            }
        }
    }

    /// Answers and approves everything until nothing moves.
    async fn drain(&mut self, life: &mut Life) {
        self.stopped_at = None;
        self.fakes.exit.send_replace(Some(0));
        self.fakes.knobs().blocked = false;
        let mut quiet = 0;
        for round in 0.. {
            assert!(round < 5_000, "seed {}: does not come to rest", self.seed);
            settle().await;
            life.reap(self).await;
            life.others.retain(|task| !task.is_finished());
            if life.release(&mut self.rng) {
                quiet = 0;
                continue;
            }
            if self.fakes.responses.lock().unwrap().is_empty() {
                self.fakes.respond(text("done"));
            }
            self.resolve(life);
            let blocked = self.rows("SELECT id FROM tool_call WHERE state = 'awaiting_input'");
            if !blocked.is_empty() && life.stops.is_empty() {
                Self::retry_blocked(life);
            }
            let paused = self.rows("SELECT id FROM conversation WHERE paused");
            if life.stops.is_empty() {
                for id in paused {
                    let engine = life.engine.clone();
                    life.others.push(tokio::spawn(async move {
                        engine.resume(&id).await.unwrap();
                    }));
                }
            }
            quiet += 1;
            if quiet > 5 && life.submits.is_empty() && life.stops.is_empty() {
                return;
            }
        }
    }

    /// The stored state, when one seed is replayed.
    fn dump(&self) {
        if std::env::var_os("NERVE_SIM_SEED").is_none() {
            return;
        }
        for row in self.rows(
            "SELECT substr(id, -4) || ' paused ' || paused || ' ' || status FROM conversation \
             UNION ALL SELECT substr(conversation_id, -4) || ' queued ' || input_id || ' ' || delivery_target || ' wake ' || wake_when_idle || ' ' || source FROM input_queue \
             UNION ALL SELECT substr(conversation_id, -4) || ' ' || sequence || ' ' || event_type \
             || ' ' || coalesce(input_id, '') || ' ' || substr(json(payload), 1, 160) \
             FROM conversation_event",
        ) {
            eprintln!("{row}");
        }
    }

    fn check(&self, engine: &Engine) {
        let seed = self.seed;
        self.dump();
        for (table, sql) in [
            ("tool_call", "SELECT state FROM tool_call"),
            ("input_queue", "SELECT input_id FROM input_queue"),
            (
                "async_bash",
                "SELECT id FROM async_bash WHERE status = 'running'",
            ),
        ] {
            let left = self.rows(sql);
            assert!(left.is_empty(), "seed {seed}: left in {table}: {left:?}");
        }
        {
            let live = engine.live();
            assert!(live.slots.is_empty(), "seed {seed}: slots are left");
            assert!(live.stopping.is_empty(), "seed {seed}: stop marks are left");
            assert!(
                live.resolving.is_empty(),
                "seed {seed}: resolutions are left"
            );
            assert!(live.requests.is_empty(), "seed {seed}: requests are left");
        }
        let events = self.rows(&format!(
            "{FAMILY} SELECT json_object('type', event_type, 'conversation', conversation_id, \
             'input', input_id, 'payload', json(payload)) \
             FROM conversation_event WHERE conversation_id IN family \
             ORDER BY conversation_id, sequence",
        ));
        let mut delivered: BTreeMap<String, usize> = BTreeMap::new();
        let mut notices = BTreeSet::new();
        let (mut calls, mut responses) = (0, 0);
        let mut open = BTreeMap::new();
        for event in events {
            let event: Value = serde_json::from_str(&event).unwrap();
            let payload = &event["payload"];
            match event["type"].as_str().unwrap() {
                "user_message" => {
                    if let Some(input) = event["input"].as_str() {
                        *delivered.entry(input.to_owned()).or_default() += 1;
                    }
                }
                "assistant_message" => {
                    calls += payload["content"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|block| block["type"] == "toolCall")
                        .count();
                }
                "tool_call_response" => responses += 1,
                _ if payload["subtype"] == "execution_state" => {
                    let running = matches!(
                        payload["transition"].as_str(),
                        Some("started" | "waiting" | "retrying")
                    );
                    open.insert(event["conversation"].to_string(), running);
                }
                _ if payload["subtype"] == "task_result" => {
                    // A command ends once; a sub-agent reports once per execution.
                    let command = payload["task"]["kind"] == "bash";
                    let id = if command {
                        payload["task"]["id"].to_string()
                    } else {
                        event["input"].to_string()
                    };
                    assert!(notices.insert((command, id)), "seed {seed}: a notice twice");
                }
                _ => {}
            }
        }
        assert!(
            !open.values().any(|running| *running),
            "seed {seed}: an execution is left open"
        );
        assert_eq!(calls, responses, "seed {seed}: calls and responses");
        for (input, accepted) in &self.inputs {
            let times = delivered.get(input).copied().unwrap_or(0);
            assert!(
                times == 1 || (!accepted && times == 0),
                "seed {seed}: {input} delivered {times} times"
            );
        }
        let commands = self.rows(&format!(
            "{FAMILY} SELECT id FROM async_bash WHERE conversation_id IN family"
        ));
        let reported = notices.iter().filter(|notice| notice.0).count();
        assert_eq!(commands.len(), reported, "seed {seed}: command notices");
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap()
}

fn run_seed(seed: u64) {
    let home = tempfile::tempdir().unwrap();
    let data_dir = home.path().join("data");
    std::fs::create_dir_all(&data_dir).unwrap();
    let fakes = Arc::new(Fakes::default());
    if seed.is_multiple_of(2) {
        fakes.approval.lock().unwrap().push("echo".into());
    }
    let mut world = World {
        data_dir,
        fakes,
        rng: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
        seed,
        inputs: BTreeMap::new(),
        calls: 0,
        stopped_at: None,
        input_since_stop: false,
        clock: Arc::default(),
        ids: Arc::default(),
    };
    let mut steps = STEPS;
    let mut created = false;
    loop {
        // Dropping the runtime with the gate is a kill: its tasks and parked jobs vanish.
        let mut engine = None;
        let finished = runtime().block_on(async {
            let mut life = world.birth().await;
            engine = Some(life.engine.probe());
            if !created {
                world.create(&life).await;
                created = true;
            }
            world.act(&mut life, &mut steps).await;
            if steps > 0 {
                return false;
            }
            world.drain(&mut life).await;
            world.check(&life.engine);
            true
        });
        // The fake host keeps each call's progress sink, and a sink holds the engine.
        world.fakes.knobs().sinks.clear();
        *world.fakes.hung.lock().unwrap() = None;
        assert!(
            engine.is_some_and(|engine| engine.strong_count() == 0),
            "the engine outlives its life; something holds it in a cycle"
        );
        if finished {
            break;
        }
    }
}

#[test]
fn any_order_of_jobs_keeps_the_invariants() {
    if let Ok(seed) = std::env::var("NERVE_SIM_SEED") {
        return run_seed(seed.parse().unwrap());
    }
    let number = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
    };
    let seeds: u64 = number("NERVE_SIM_SEEDS").unwrap_or(50);
    // Seeds are independent; a large run spreads them over `NERVE_SIM_THREADS` and
    // goes in batches that begin at `NERVE_SIM_FIRST`.
    let threads = number("NERVE_SIM_THREADS").unwrap_or(1).max(1);
    let first = number("NERVE_SIM_FIRST").unwrap_or(1);
    let next = AtomicU64::new(first);
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed >= first + seeds || !failed.lock().unwrap().is_empty() {
                        break;
                    }
                    if std::panic::catch_unwind(|| run_seed(seed)).is_err() {
                        failed.lock().unwrap().push(seed);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(
        failed.is_empty(),
        "replay with NERVE_SIM_SEED of {failed:?}"
    );
}
