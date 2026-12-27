//! `String.prototype.replace` with a pattern from a model: JavaScript's matching and
//! replacement patterns, stopped after a time limit.

use crate::limited::{LimitedAllocator, describe_value};
use rquickjs::{Context, Function, Runtime};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(10);
const MEMORY_BYTES: usize = 512 * 1024 * 1024;

const RUN: &str = r#"(content, source, flags, replacement, all) => {
  const global = new RegExp(source, flags + "g");
  let matches = 0;
  for (const match of content.matchAll(global)) matches += 1;
  const text = content.replace(all ? global : new RegExp(source, flags), replacement).toWellFormed();
  return [matches, text];
}"#;

#[derive(Debug, PartialEq, Eq)]
pub struct Replaced {
    /// Matches of the pattern in the whole text, also when only the first is replaced.
    pub matches: usize,
    pub text: String,
}

/// `flags` must not contain `g`; `all` says whether every match is replaced. The error is
/// the thrown message.
pub fn regex_replace(
    content: &str,
    source: &str,
    flags: &str,
    replacement: &str,
    all: bool,
) -> Result<Replaced, String> {
    let runtime = Runtime::new_with_alloc(LimitedAllocator {
        limit: MEMORY_BYTES,
        used: 0,
        exhausted: Arc::new(AtomicBool::new(false)),
    })
    .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + TIMEOUT;
    runtime.set_interrupt_handler(Some(Box::new(move || Instant::now() >= deadline)));
    let context = Context::full(&runtime).map_err(|e| e.to_string())?;
    context.with(|ctx| {
        let run = || -> rquickjs::Result<(usize, String)> {
            let function: Function = ctx.eval(RUN)?;
            let result: rquickjs::Array =
                function.call((content, source, flags, replacement, all))?;
            Ok((result.get(0)?, result.get(1)?))
        };
        match run() {
            Ok((matches, text)) => Ok(Replaced { matches, text }),
            Err(rquickjs::Error::Exception) if Instant::now() >= deadline => {
                Err("Regular expression timed out".to_string())
            }
            Err(rquickjs::Error::Exception) => {
                let value = ctx.catch();
                Err(
                    match value
                        .as_object()
                        .and_then(|o| rquickjs::Exception::from_object(o.clone()))
                    {
                        Some(exception) => exception.message().unwrap_or_default(),
                        None => describe_value(&ctx, value),
                    },
                )
            }
            Err(error) => Err(error.to_string()),
        }
    })
}
