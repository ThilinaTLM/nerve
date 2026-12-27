use std::path::Path;
use std::sync::Arc;

use rquickjs::function::{Args, IntoArgs};
use rquickjs::{Context, Ctx, FromJs, Function, Object, Runtime};

/// The text of `compat.bundle.js`.
#[derive(Clone)]
pub struct CompatBundle(Arc<str>);

impl CompatBundle {
    pub const FILE: &'static str = "compat.bundle.js";

    /// Reads the bundle from the server package's `sandbox/` folder.
    pub fn load(sandbox_dir: &Path) -> std::io::Result<Self> {
        let source = std::fs::read_to_string(sandbox_dir.join(Self::FILE))?;
        Ok(Self(source.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JsError {
    /// The time limit or a cancellation stopped the script.
    #[error("The script was interrupted.")]
    Interrupted,
    /// The library threw.
    #[error("{0}")]
    Thrown(String),
    /// QuickJS itself failed, for example out of memory.
    #[error("{0}")]
    Engine(String),
}

pub(super) struct Engine {
    context: Context,
}

impl Engine {
    /// `interrupted` is polled while a script runs and stops it by returning true.
    pub fn new(
        bundle: &CompatBundle,
        memory_limit: usize,
        stack_limit: usize,
        interrupted: impl FnMut() -> bool + 'static,
    ) -> Result<Self, JsError> {
        let failed = |error: rquickjs::Error| JsError::Engine(error.to_string());
        let runtime = Runtime::new().map_err(failed)?;
        runtime.set_memory_limit(memory_limit);
        runtime.set_max_stack_size(stack_limit);
        runtime.set_interrupt_handler(Some(Box::new(interrupted)));
        let context = Context::full(&runtime).map_err(failed)?;
        context.with(|ctx| {
            ctx.eval::<(), _>(bundle.0.as_bytes())
                .map_err(|error| describe(&ctx, error))
        })?;
        Ok(Self { context })
    }

    /// Calls `globalThis.compat.<name>`.
    pub fn call<A, R>(&self, name: &str, args: A) -> Result<R, JsError>
    where
        A: for<'js> IntoArgs<'js>,
        R: for<'js> FromJs<'js>,
    {
        self.context.with(|ctx| {
            let run = || -> rquickjs::Result<R> {
                let compat: Object = ctx.globals().get("compat")?;
                let function: Function = compat.get(name)?;
                let mut list = Args::new(ctx.clone(), args.num_args());
                args.into_args(&mut list)?;
                function.call_arg(list)
            };
            run().map_err(|error| describe(&ctx, error))
        })
    }
}

fn describe(ctx: &Ctx<'_>, error: rquickjs::Error) -> JsError {
    if !matches!(error, rquickjs::Error::Exception) {
        return JsError::Engine(error.to_string());
    }
    let thrown = ctx.catch();
    let message = thrown.as_exception().and_then(|e| e.message());
    match message {
        // QuickJS reports an interrupt handler as an uncatchable InternalError.
        Some(message) if message == "interrupted" => JsError::Interrupted,
        Some(message) => JsError::Thrown(message),
        None => JsError::Engine("The script failed without an error.".to_owned()),
    }
}
