//! Repository commands. See `docs/proposals/rust-migration/areas/12-repository-releases.md`.

use std::process::ExitCode;

mod check;
mod clean_agents;
#[cfg(feature = "compare")]
mod compare;
mod dev;
#[cfg(feature = "compare")]
mod fake_provider;
mod files;
mod fix;
mod inventory;
mod js;
mod lab;
mod licenses;
mod pack;
mod plan;
mod policies;
mod run;
mod slot;
mod test;

const USAGE: &str = "usage: xtask <command>
  dev [--slot N] [--release|--perf] [app args]
  server [--slot N] [--release]
  lab [mock] [lab args]
  check [rust|desktop|web|js|packages|website|policies|format]... [--base REV] [--dry-run]
  fix [--base REV]
  ci-plan [--base REV]
  clean-agents [--below GB] [--stale-hours N] [--dry-run]
  js [build|check|test] [--out DIR]
  pack server|gpui|web|launchers [--triple T --bin FILE] [--out DIR]
  verify-packages [DIR]
  test [--full | --base REV | <package>...]
  inventory [--reference DIR] [--out DIR]
  compare <scenario>... | --all | --list | --coverage
      (--self | --candidate PATH) [--candidate-only] [--assets DIR]
      [--reference DIR] [--keep]
  fake-provider --script FILE [--port N]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("dev") => finish(dev::run_dev(&args.collect::<Vec<_>>())),
        Some("server") => finish(dev::run_server(&args.collect::<Vec<_>>())),
        Some("lab") => finish(lab::run_lab(&args.collect::<Vec<_>>())),
        Some("check") => finish(check::run_check(&args.collect::<Vec<_>>())),
        Some("clean-agents") => finish(clean_agents::run_clean(&args.collect::<Vec<_>>())),
        Some("fix") => finish(fix::run_fix(&args.collect::<Vec<_>>())),
        Some("ci-plan") => finish(plan::run_ci_plan(&args.collect::<Vec<_>>())),
        Some("test") => finish(test::run_tests(&args.collect::<Vec<_>>())),
        Some("js") => finish(js::run_js(&args.collect::<Vec<_>>())),
        Some("verify-packages") => finish(pack::run_verify(&args.collect::<Vec<_>>())),
        Some("pack") => finish(pack::run_pack(&args.collect::<Vec<_>>())),
        Some("inventory") => inventory::run(args),
        #[cfg(feature = "compare")]
        Some("compare") => compare::run(args.collect()),
        #[cfg(feature = "compare")]
        Some("fake-provider") => fake_provider::run(args.collect()),
        #[cfg(not(feature = "compare"))]
        Some("compare" | "fake-provider") => with_compare_feature(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn finish(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the same command line in an `xtask` built with the `compare` feature.
#[cfg(not(feature = "compare"))]
fn with_compare_feature() -> ExitCode {
    let status = std::process::Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "run",
            "--quiet",
            "--package",
            "xtask",
            "--features",
            "compare",
            "--",
        ])
        .args(std::env::args_os().skip(1))
        .status();
    match status {
        Ok(status) => status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .map_or(ExitCode::FAILURE, ExitCode::from),
        Err(error) => {
            eprintln!("xtask: cannot run cargo: {error}");
            ExitCode::FAILURE
        }
    }
}
