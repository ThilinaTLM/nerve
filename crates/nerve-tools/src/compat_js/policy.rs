use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::engine::{CompatBundle, Engine, JsError};

const SHELL_LIMIT: Duration = Duration::from_secs(1);
const CALL_LIMIT: Duration = Duration::from_secs(10);
const DIFF_LIMIT: Duration = Duration::from_secs(60);
const MEMORY_LIMIT: usize = 256 * 1024 * 1024;
const STACK_LIMIT: usize = 4 * 1024 * 1024;
const THREAD_STACK: usize = 8 * 1024 * 1024;

/// One entry of `shell-quote`'s parse result.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ShellEntry {
    Word(String),
    /// A control operator; `op` is `"glob"` for a word with `*` or `?`.
    Operator {
        op: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<String>,
    },
    Comment {
        comment: String,
    },
}

/// One error of `typebox`'s `Value.Errors`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaError {
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default)]
    pub instance_path: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub required_properties: Option<Vec<String>>,
}

struct Running {
    engine: Engine,
    deadline: Rc<Cell<Instant>>,
}

impl Running {
    fn start(bundle: &CompatBundle) -> Result<Self, JsError> {
        let deadline = Rc::new(Cell::new(Instant::now() + CALL_LIMIT));
        let limit = deadline.clone();
        let engine = Engine::new(bundle, MEMORY_LIMIT, STACK_LIMIT, move || {
            Instant::now() >= limit.get()
        })?;
        Ok(Self { engine, deadline })
    }
}

type Job = Box<dyn FnOnce(&mut Option<Running>, &CompatBundle) + Send>;

/// The libraries that permission checks and argument validation need, on one thread with a
/// long-lived runtime. Cloning shares the thread, which ends with the last clone.
#[derive(Clone)]
pub struct PolicyHost {
    jobs: mpsc::Sender<Job>,
}

impl PolicyHost {
    pub fn start(bundle: CompatBundle) -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("nerve-compat-policy".to_owned())
            .stack_size(THREAD_STACK)
            .spawn(move || {
                let mut running = None;
                for job in queue {
                    job(&mut running, &bundle);
                }
            })?;
        Ok(Self { jobs })
    }

    /// `path.posix.matchesGlob(path, pattern)`; `nocase` is Node's on macOS and Windows.
    pub fn glob(&self, path: &str, pattern: &str, nocase: bool) -> Result<bool, JsError> {
        let (path, pattern) = (path.to_owned(), pattern.to_owned());
        self.run(CALL_LIMIT, move |engine| {
            engine.call("glob", (path, pattern, nocase))
        })
    }

    /// `shell-quote`'s `parse`, with variables kept as `$name`.
    pub fn shell_parse(&self, command: &str) -> Result<Vec<ShellEntry>, JsError> {
        let command = command.to_owned();
        let json: String = self.run(SHELL_LIMIT, move |engine| {
            engine.call("shellParse", (command,))
        })?;
        from_json(&json)
    }

    /// `Value.Check` and, for invalid arguments, `Value.Errors`. Both inputs are JSON text.
    pub fn check_arguments(
        &self,
        schema: &str,
        arguments: &str,
    ) -> Result<Option<Vec<SchemaError>>, JsError> {
        let (schema, arguments) = (schema.to_owned(), arguments.to_owned());
        let errors: Option<String> = self.run(CALL_LIMIT, move |engine| {
            engine.call("checkArguments", (schema, arguments))
        })?;
        errors.as_deref().map(from_json).transpose()
    }

    /// The unified diff that `edit` reports, without file headers.
    pub fn diff(&self, before: &str, after: &str) -> Result<String, JsError> {
        let (before, after) = (before.to_owned(), after.to_owned());
        self.run(DIFF_LIMIT, move |engine| {
            engine.call("diff", (before, after))
        })
    }

    fn run<T: Send + 'static>(
        &self,
        limit: Duration,
        call: impl FnOnce(&Engine) -> Result<T, JsError> + Send + 'static,
    ) -> Result<T, JsError> {
        let (reply, result) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |slot, bundle| {
            let outcome = (|| {
                let running = match slot {
                    Some(running) => running,
                    None => slot.insert(Running::start(bundle)?),
                };
                running.deadline.set(Instant::now() + limit);
                call(&running.engine)
            })();
            // A runtime that was stopped or ran out of memory is not used again.
            if matches!(outcome, Err(JsError::Interrupted | JsError::Engine(_))) {
                *slot = None;
            }
            let _ = reply.send(outcome);
        });
        let gone = || JsError::Engine("The policy host stopped.".to_owned());
        self.jobs.send(job).map_err(|_| gone())?;
        result.recv().map_err(|_| gone())?
    }
}

fn from_json<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, JsError> {
    serde_json::from_str(json).map_err(|error| JsError::Engine(error.to_string()))
}

#[cfg(test)]
#[path = "tests/policy.rs"]
mod tests;
