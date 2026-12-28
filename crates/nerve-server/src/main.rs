use std::path::PathBuf;
use std::process::ExitCode;

use nerve_config::home::resources::{HostFacts, command_memory_bytes};
use nerve_contracts::DaemonCrashReportKind;
use nerve_server::daemon::{self, Ended, Options};
use nerve_server::diagnostics::crash::{self, Crash};
use nerve_server::diagnostics::layer::LogSink;
use nerve_server::diagnostics::{logging, report};
use nerve_server::{assets, cli, config, env};
use nerve_storage::StorageError;
use nerve_storage::paths::resolve_home;

/// glibc keeps an arena per thread and rarely returns what a burst of large contexts used.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[global_allocator]
static ALLOCATOR: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

/// jemalloc reads this symbol when it starts. Freed memory goes back to the system after a
/// second, by a background thread, so also while the server is idle.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[allow(non_upper_case_globals)]
#[unsafe(export_name = "malloc_conf")]
pub static malloc_conf: Option<&'static std::ffi::c_char> = {
    let text = c"background_thread:true,dirty_decay_ms:1000,muzzy_decay_ms:0,narenas:4";
    // SAFETY: a C string literal has at least its terminator.
    Some(unsafe { &*text.as_ptr() })
};

const SHUTDOWN_ON_STDIN_CLOSE: &str = "NERVE_SHUTDOWN_ON_STDIN_CLOSE";

fn main() -> ExitCode {
    std::sync::LazyLock::force(&crash::PROCESS_START);
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `web` prints its own version, the line the release smoke test compares.
    if args.first().is_none_or(|arg| arg != "web") && args.iter().any(|arg| arg == "--version") {
        println!("nerve-server {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if args.first().is_some_and(|arg| {
        arg == "pair"
            || arg == "web"
            || arg == "storage"
            || arg == "migrate"
            || arg == cli::GIT_READER
    }) {
        return subcommand(&args);
    }
    let stop_on_stdin_close =
        std::env::var_os(SHUTDOWN_ON_STDIN_CLOSE).is_some_and(|value| value == "1");
    // SAFETY: no other thread exists yet.
    unsafe {
        // A nested daemon usually has empty stdin and would stop at once.
        std::env::remove_var(SHUTDOWN_ON_STDIN_CLOSE);
        env::prepare_network_environment();
    }
    let log_sink = LogSink::default();
    logging::init(log_sink.clone());
    env::raise_file_limit();
    if let Err(error) = report::install(resolve_home(std::env::var_os("NERVE_HOME"))) {
        tracing::warn!(%error, "cannot handle the report signal");
    }
    let home = resolve_home(std::env::var_os("NERVE_HOME"));
    match run(args, home.clone(), stop_on_stdin_close, log_sink) {
        Ok(Ended::Stopped) => ExitCode::SUCCESS,
        Ok(Ended::Crashed) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("[nerve] {error:#}");
            // Another daemon owning the home is not a crash of this one.
            if !matches!(
                error.downcast_ref::<StorageError>(),
                Some(StorageError::LeaseConflict)
            ) {
                let crash =
                    Crash::new(DaemonCrashReportKind::StartupError, "Daemon startup failed")
                        .error(format!("{error:#}"));
                crash::write(&home, crash);
            }
            ExitCode::FAILURE
        }
    }
}

fn subcommand(args: &[String]) -> ExitCode {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    match runtime {
        Ok(runtime) => ExitCode::from(runtime.block_on(cli::dispatch(args)).unwrap_or(1)),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(
    args: Vec<String>,
    home: PathBuf,
    stop_on_stdin_close: bool,
    log_sink: LogSink,
) -> anyhow::Result<Ended> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let env = std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .collect();
    let saved = runtime.block_on(config::saved_settings(&home))?;
    let bootstrap = config::resolve(&args, &env, &home, &saved)?;
    let containment = contain_processes()?;
    let options = Options {
        containment,
        home,
        bootstrap,
        assets: assets::Assets::locate(std::env::var_os("NERVE_ASSETS_DIR")),
        node: std::env::var_os("NERVE_NODE"),
        stop_on_stdin_close,
        log_sink,
    };
    let _ = report::RUNTIME.set(runtime.handle().clone());
    runtime.block_on(daemon::run(options))
}

/// Sets up process containment, before anything can spawn. Without a delegated
/// scope or a given cgroup root, and on macOS, processes may run uncontained.
fn contain_processes() -> anyhow::Result<serde_json::Value> {
    let is = |name: &str| std::env::var_os(name).is_some_and(|value| value == "1");
    let delegated = is("NERVE_LINUX_DELEGATED_CGROUP");
    let promised =
        delegated || std::env::var_os("NERVE_CGROUP_ROOT").is_some_and(|value| !value.is_empty());
    let allow = is("NERVE_ALLOW_UNCONTAINED_PROCESSES")
        || cfg!(target_os = "macos")
        || (cfg!(target_os = "linux") && !promised);
    let memory = command_memory_bytes(HostFacts::detect().total_memory_bytes);
    let status =
        nerve_process::capabilities::initialize_managed_process_host(delegated, allow, memory)
            .map_err(anyhow::Error::msg)?;
    let mut value = serde_json::json!({
        "backend": status.backend,
        "hardLimitsAvailable": status.hard_limits_available,
        "enforcement": status.enforcement,
    });
    if let Some(detail) = status.detail {
        value["detail"] = detail.into();
    }
    Ok(value)
}
