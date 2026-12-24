use std::process::ExitCode;

use nerve_server::daemon::{self, Options};
use nerve_server::diagnostics::layer::{ApplicationLogLayer, LogSink};
use nerve_server::{assets, config, env};
use nerve_storage::paths::resolve_home;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

const SHUTDOWN_ON_STDIN_CLOSE: &str = "NERVE_SHUTDOWN_ON_STDIN_CLOSE";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version") {
        println!("nerve-server {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let stop_on_stdin_close =
        std::env::var_os(SHUTDOWN_ON_STDIN_CLOSE).is_some_and(|value| value == "1");
    // SAFETY: no other thread exists yet.
    unsafe {
        // A nested daemon usually has empty stdin and would stop at once.
        std::env::remove_var(SHUTDOWN_ON_STDIN_CLOSE);
        env::prepare_network_environment();
    }
    // `NERVE_LOG` filters as `RUST_LOG` would. Writing to a closed pipe is ignored.
    let log_sink = LogSink::default();
    let printed = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_env("NERVE_LOG")
                .unwrap_or_else(|_| "info".into()),
        );
    tracing_subscriber::registry()
        .with(printed)
        .with(ApplicationLogLayer(log_sink.clone()))
        .init();
    env::raise_file_limit();
    match run(args, stop_on_stdin_close, log_sink) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("[nerve] {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>, stop_on_stdin_close: bool, log_sink: LogSink) -> anyhow::Result<()> {
    let options = Options {
        home: resolve_home(std::env::var_os("NERVE_HOME")),
        bootstrap: config::resolve(&args, |name| std::env::var(name).ok())?,
        assets: assets::Assets::locate(std::env::var_os("NERVE_ASSETS_DIR")),
        node: std::env::var_os("NERVE_NODE"),
        stop_on_stdin_close,
        log_sink,
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(daemon::run(options))
}
