//! `xtask test [--full | <package>...]`: `cargo test` for the backend's default
//! members, for named packages, or for the clients too.

use crate::check::CLIENT_PACKAGES;
use crate::run::{cargo, run};

pub fn run_tests(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--full") {
        if args.len() > 1 {
            return Err("--full takes no other arguments".to_owned());
        }
        run(cargo(["test"]))?;
        // A second build: the clients' features must not reach the backend.
        let mut clients = cargo(["test"]);
        for package in CLIENT_PACKAGES {
            clients.args(["-p", package]);
        }
        return run(clients);
    }
    let mut test = cargo(["test"]);
    for package in args {
        if package.starts_with('-') {
            return Err(format!("unknown option `{package}`"));
        }
        test.args(["-p", package]);
    }
    run(test)
}
