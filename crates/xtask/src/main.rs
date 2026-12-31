//! Repository commands. See the crate's `README.md`.

use std::process::ExitCode;

mod android;
mod check;
mod clean_agents;
mod copy_secrets;
mod dev;
#[cfg(feature = "scenario")]
mod fake_provider;
mod files;
mod fix;
mod gen_ts;
mod js;
mod lab;
mod licenses;
mod pack;
mod plan;
mod policies;
#[cfg(feature = "scenario")]
mod qa;
mod release;
mod run;
#[cfg(feature = "scenario")]
mod scenario;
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
  ci-plan [--base REV [--no-macos]]
  clean-agents [--below GB] [--stale-hours N] [--dry-run]
  js [build|check|test] [--out DIR]
  pack server|gpui|web|launchers [--triple T --bin FILE] [--out DIR]
  verify-packages [DIR]
  web [--slot N] [--release] [web args]
  android [--release|--package] [--target arm64-v8a|x86_64] [--install]
  web-build [--release] [--serve|--npm [--out DIR]]
  storage copy|rehearse|validate-history|migrator-check [args]
  storage copy-secrets --slot N [--source HOME] [--access-tokens]
  release list|checksums|verify|dist-tag|prepare|commit|cut|watch [args]
  test [--full | --base REV | <package>...]
  gen-ts [--check]
  qa serve|ask|rpc [args]
  scenario [<name>...] [--server PATH] [--assets DIR] [--keep]
  fake-provider --script FILE [--port N]";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("dev") => finish(dev::run_dev(&args.collect::<Vec<_>>())),
        Some("server") => finish(dev::run_server(&args.collect::<Vec<_>>())),
        Some("android") => finish(android::run_android(&args.collect::<Vec<_>>())),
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
        Some("gen-ts") => finish(gen_ts::run_gen_ts(&args.collect::<Vec<_>>())),
        #[cfg(feature = "scenario")]
        Some("scenario") => scenario::run(args.collect()),
        #[cfg(feature = "scenario")]
        Some("qa") => qa::run(args.collect()),
        #[cfg(feature = "scenario")]
        Some("fake-provider") => fake_provider::run(args.collect()),
        #[cfg(not(feature = "scenario"))]
        Some("scenario" | "fake-provider" | "qa") => with_scenario_feature(),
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

/// Runs the same command line in an `xtask` built with the `scenario` feature.
#[cfg(not(feature = "scenario"))]
fn with_scenario_feature() -> ExitCode {
    let status = std::process::Command::new(env!("CARGO"))
        // The caller's directory stays, so that relative paths mean the same.
        .args([
            "run",
            "--quiet",
            "--manifest-path",
            concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
            "--features",
            "scenario",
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
