//! `xtask gen-ts [--check]`: the TypeScript types generated from the contracts.
//! The generator is an example of `nerve-contracts`, so that `xtask` itself
//! stays quick to build.

use crate::run::{command, run};

pub fn run_gen_ts(args: &[String]) -> Result<(), String> {
    let mut cargo = command("cargo");
    cargo.args(["run", "-p", "nerve-contracts", "--example", "gen_ts", "--"]);
    match args {
        [] => {}
        [flag] if flag == "--check" => {
            cargo.arg(flag);
        }
        _ => return Err("usage: xtask gen-ts [--check]".to_owned()),
    }
    run(cargo)
}
