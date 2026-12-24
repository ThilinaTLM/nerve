//! `xtask dev [--slot N] [app args]`: the desktop client on a development
//! slot. Until the Rust server exists it runs today's script, which builds and
//! starts the TypeScript server, so it needs `pnpm install`.

use crate::run::{command, run};

pub fn run_dev(args: &[String]) -> Result<(), String> {
    let mut dev = command("pnpm");
    dev.args(["--silent", "gpui:dev"]).args(args);
    run(dev)
}
