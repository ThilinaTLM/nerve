//! `xtask fix`: the formatters and the safe lint fixes. Clippy's are not
//! applied automatically.

use crate::run::{cargo, command, run};

pub fn run_fix(args: &[String]) -> Result<(), String> {
    if !args.is_empty() {
        return Err("usage: xtask fix".to_owned());
    }
    run(cargo(["fmt", "--all"]))?;
    let mut eslint = command("pnpm");
    eslint.args(["exec", "eslint", "--fix", "js", "packages/website"]);
    run(eslint)?;
    let mut format = command("pnpm");
    format.args(["exec", "oxfmt"]);
    run(format)
}
