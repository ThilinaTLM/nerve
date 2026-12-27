//! A synchronous predicate: a script that defines `enable(context)`. It may not
//! generate code, has no host and is true only when it returns `true`.

use crate::limited::{LimitedAllocator, describe_value};
use rquickjs::{Context, Runtime, context::EvalOptions};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_millis(50);
const MEMORY_BYTES: usize = 32 * 1024 * 1024;

/// Removes every way to turn a string into code, and freezes `context` deeply.
const SETUP: &str = r#"(json) => {
  const refuse = function () {
    throw new EvalError("Code generation from strings disallowed for this context");
  };
  for (const sample of [function () {}, async function () {}, function* () {}, async function* () {}]) {
    const prototype = Object.getPrototypeOf(sample);
    refuse.prototype = Function.prototype;
    Object.defineProperty(prototype, "constructor", { value: refuse, writable: false, configurable: false });
  }
  globalThis.Function = refuse;
  globalThis.eval = refuse;
  const freeze = (value) => {
    if (!value || typeof value !== "object") return value;
    Object.values(value).forEach(freeze);
    return Object.freeze(value);
  };
  Object.defineProperty(globalThis, "context", { value: freeze(JSON.parse(json)), enumerable: true });
}"#;

/// Runs `code` and then `enable(context)`. `context_json` becomes the frozen global
/// `context`. The error is the thrown message.
pub fn evaluate(code: &str, context_json: &str, filename: &str) -> Result<bool, String> {
    let exhausted = Arc::new(AtomicBool::new(false));
    let runtime = Runtime::new_with_alloc(LimitedAllocator {
        limit: MEMORY_BYTES,
        used: 0,
        exhausted: exhausted.clone(),
    })
    .map_err(|e| e.to_string())?;
    runtime.set_max_stack_size(256 * 1024);
    // Armed once the setup has run, so that only the predicate is timed.
    let deadline = Arc::new(OnceLock::<Instant>::new());
    let timed_out = Arc::new(AtomicBool::new(false));
    let (armed, stopped) = (deadline.clone(), timed_out.clone());
    runtime.set_interrupt_handler(Some(Box::new(move || {
        let due = armed.get().is_some_and(|at| Instant::now() >= *at);
        if due {
            stopped.store(true, Ordering::Release);
        }
        due
    })));
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    let result = context.with(|ctx| {
        let thrown = |error: rquickjs::Error| match error {
            rquickjs::Error::Exception => {
                let value = ctx.catch();
                match value
                    .as_object()
                    .and_then(|o| rquickjs::Exception::from_object(o.clone()))
                {
                    Some(exception) => exception.message().unwrap_or_default(),
                    None => describe_value(&ctx, value),
                }
            }
            other => other.to_string(),
        };
        let setup: rquickjs::Function = ctx.eval(SETUP).map_err(thrown)?;
        setup.call::<_, ()>((context_json,)).map_err(thrown)?;
        let _ = deadline.set(Instant::now() + TIMEOUT);
        let mut options = EvalOptions::default();
        options.global = true;
        options.strict = true;
        options.filename = Some(filename.to_string());
        let value: rquickjs::Value = ctx
            .eval_with_options(
                format!("\"use strict\";\n{code}\n; enable(context);"),
                options,
            )
            .map_err(thrown)?;
        Ok(value.as_bool() == Some(true))
    });
    if timed_out.load(Ordering::Acquire) {
        return Err(format!(
            "Script execution timed out after {}ms",
            TIMEOUT.as_millis()
        ));
    }
    if exhausted.load(Ordering::Acquire) {
        return Err("Script exceeded its memory limit".into());
    }
    result
}

#[cfg(test)]
#[path = "tests/predicate.rs"]
mod tests;
