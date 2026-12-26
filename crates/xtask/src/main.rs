//! Repository commands. See `docs/proposals/rust-migration/areas/12-repository-releases.md`.

use std::process::ExitCode;

mod check;
mod clean_agents;
#[cfg(feature = "compare")]
mod compare;
mod copy_secrets;
mod dev;
#[cfg(feature = "compare")]
mod fake_provider;
mod files;
mod fix;
mod gen_ts;
mod inventory;
mod js;
mod lab;
mod licenses;
mod pack;
mod plan;
mod policies;
mod release;
mod run;
mod slot;
mod storage;
mod test;
mod web;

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
  web [--slot N] [--release] [web args]
  web-build [--release] [--serve|--npm [--out DIR]]
  storage copy|rehearse|validate-history|migrator-check [args]
  storage copy-secrets --slot N [--source HOME] [--access-tokens]
  release list|checksums|verify|dist-tag|prepare|commit [args]
  test [--full | --base REV | <package>...]
  inventory [--reference DIR] [--out DIR]
  gen-ts [--check]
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
        Some("web") => finish(web::run_web(&args.collect::<Vec<_>>())),
        Some("web-build") => finish(web::run_web_build(&args.collect::<Vec<_>>())),
        Some("release") => finish(release::run_release(&args.collect::<Vec<_>>())),
        Some("storage") => {
            let args: Vec<String> = args.collect();
            finish(match args.split_first() {
                Some((name, rest)) if name == "copy-secrets" => {
                    copy_secrets::run_copy_secrets(rest)
                }
                _ => storage::run_storage(&args),
            })
        }
        Some("inventory") => inventory::run(args),
        Some("gen-ts") => finish(gen_ts::run_gen_ts(&args.collect::<Vec<_>>())),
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
        // The caller's directory stays, so that relative paths mean the same.
        .args([
            "run",
            "--quiet",
            "--manifest-path",
            concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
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
