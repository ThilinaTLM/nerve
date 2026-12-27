//! ECMAScript regular expressions.
//!
//! Two engines, because only one can be stopped:
//!
//! - [`Regex`] (`regress`, pure Rust) has no time limit. Use it only for patterns written
//!   in this repository.
//! - `BoundedRegex` (QuickJS, feature `bounded-regex`) stops after a time limit. Use it for
//!   every pattern from a user, a model or a file.

/// A trusted ECMAScript pattern; see [`regress::Regex`]. Offsets are bytes: convert with
/// [`crate::utf16::unit_offset`].
pub use regress::Regex;

#[cfg(feature = "bounded-regex")]
pub use bounded::{BoundedRegex, Captures, RegexError};

#[cfg(feature = "bounded-regex")]
mod bounded {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use rquickjs::{CatchResultExt, Context, Function, Runtime, Value};

    use crate::utf16;

    /// Why a [`BoundedRegex`] failed.
    #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
    pub enum RegexError {
        /// `new RegExp` threw. The wording is QuickJS's, not V8's.
        #[error("{0}")]
        Syntax(String),
        /// Matching took longer than the limit.
        #[error("Regular expression timed out")]
        Timeout,
        /// Out of memory, or the engine could not start.
        #[error("Regular expression engine failed: {0}")]
        Engine(String),
    }

    /// The result of one match, as `regexp.exec(text)` returns it.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Captures {
        /// `match.index`, in UTF-16 units.
        pub index: usize,
        /// End of the whole match, in UTF-16 units.
        pub end: usize,
        /// The whole match and then every group; `None` for a group that did not take part.
        pub groups: Vec<Option<String>>,
    }

    /// `new RegExp(pattern, flags)` with a time limit on each use. It is `Send` and `Sync`;
    /// each thread keeps one QuickJS runtime for all of them.
    #[derive(Debug, Clone)]
    pub struct BoundedRegex {
        pattern: String,
        flags: String,
        limit: Duration,
    }

    impl BoundedRegex {
        /// Compiles once to report syntax errors.
        pub fn new(pattern: &str, flags: &str, limit: Duration) -> Result<Self, RegexError> {
            let regex = Self {
                pattern: pattern.to_owned(),
                flags: flags.to_owned(),
                limit,
            };
            regex.run("", None)?;
            Ok(regex)
        }

        /// `regexp.test(text)` with `lastIndex` 0.
        pub fn is_match(&self, text: &str) -> Result<bool, RegexError> {
            Ok(self.captures_at(text, 0)?.is_some())
        }

        /// `regexp.exec(text)` with `lastIndex` 0.
        pub fn captures(&self, text: &str) -> Result<Option<Captures>, RegexError> {
            self.captures_at(text, 0)
        }

        /// `regexp.exec(text)` with `lastIndex = from` (UTF-16 units). As in JavaScript,
        /// `from` counts only with the flag `g` or `y`.
        pub fn captures_at(&self, text: &str, from: usize) -> Result<Option<Captures>, RegexError> {
            let Some(indices) = self.run(text, Some(from))? else {
                return Ok(None);
            };
            // Slicing here keeps half surrogate pairs from failing the conversion.
            let groups = indices
                .iter()
                .map(|range| {
                    range.map(|(start, end)| utf16::slice(text, start as i64, Some(end as i64)))
                })
                .collect();
            let (index, end) = indices.first().copied().flatten().unwrap_or_default();
            Ok(Some(Captures { index, end, groups }))
        }

        /// Without `from`, only compiles.
        fn run(&self, text: &str, from: Option<usize>) -> Result<Option<Ranges>, RegexError> {
            ENGINE.with(|engine| {
                let engine = engine.as_ref().map_err(Clone::clone)?;
                engine.deadline.set(Instant::now().checked_add(self.limit));
                engine.timed_out.set(false);
                let result = engine.context.with(|ctx| {
                    let run = || -> rquickjs::Result<Result<Option<Ranges>, RegexError>> {
                        let function: Function = ctx.globals().get("run")?;
                        let found: Value = function.call((
                            self.pattern.as_str(),
                            self.flags.as_str(),
                            from.map(|_| text),
                            from.unwrap_or(0),
                        ))?;
                        if let Some(message) = found.as_string() {
                            return Ok(Err(RegexError::Syntax(message.to_string()?)));
                        }
                        let Some(found) = found.as_array() else {
                            return Ok(Ok(None));
                        };
                        let ranges = found
                            .iter::<Option<Vec<usize>>>()
                            .map(|range| Ok(range?.map(|r| (r[0], r[1]))))
                            .collect::<rquickjs::Result<Ranges>>()?;
                        Ok(Ok(Some(ranges)))
                    };
                    run().catch(&ctx).map_err(|error| error.to_string())
                });
                engine.deadline.set(None);
                result.unwrap_or_else(|message| {
                    Err(if engine.timed_out.get() {
                        RegexError::Timeout
                    } else {
                        RegexError::Engine(message)
                    })
                })
            })
        }
    }

    type Ranges = Vec<Option<(usize, usize)>>;

    const SCRIPT: &str = r#"
        const cache = new Map();
        globalThis.run = (pattern, flags, text, from) => {
            const key = flags + "/" + pattern;
            let re = cache.get(key);
            if (!re) {
                try {
                    // "d" adds the indices; check the given flags first, so it cannot repeat.
                    re = new RegExp(pattern, flags);
                    if (!flags.includes("d")) re = new RegExp(pattern, flags + "d");
                } catch (error) {
                    return "SyntaxError: " + error.message;
                }
                if (cache.size >= 128) cache.clear();
                cache.set(key, re);
            }
            if (text === undefined || text === null) return null;
            re.lastIndex = from;
            const match = re.exec(text);
            return match && Array.from(match.indices, (range) => range ?? null);
        };
    "#;

    struct Engine {
        context: Context,
        deadline: Rc<Cell<Option<Instant>>>,
        timed_out: Rc<Cell<bool>>,
    }

    impl Engine {
        fn new() -> Result<Self, RegexError> {
            let failed = |error: rquickjs::Error| RegexError::Engine(error.to_string());
            let runtime = Runtime::new().map_err(failed)?;
            runtime.set_memory_limit(128 * 1024 * 1024);
            let deadline = Rc::new(Cell::new(None::<Instant>));
            let timed_out = Rc::new(Cell::new(false));
            let (limit, fired) = (deadline.clone(), timed_out.clone());
            // QuickJS also calls this from inside regular expression backtracking.
            runtime.set_interrupt_handler(Some(Box::new(move || {
                let late = limit.get().is_some_and(|limit| Instant::now() >= limit);
                if late {
                    fired.set(true);
                }
                late
            })));
            let context = Context::full(&runtime).map_err(failed)?;
            context
                .with(|ctx| ctx.eval::<(), _>(SCRIPT))
                .map_err(failed)?;
            Ok(Self {
                context,
                deadline,
                timed_out,
            })
        }
    }

    thread_local! {
        static ENGINE: Result<Engine, RegexError> = Engine::new();
    }
}
