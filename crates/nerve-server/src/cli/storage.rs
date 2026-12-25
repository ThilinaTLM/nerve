//! The hidden `nerve-server storage` subcommands, which `xtask` calls.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nerve_storage::tools::copy_home;

use crate::config::argument;

const USAGE: &str =
    "Usage: nerve-server storage copy --from <home> --to <home> [--keep-oauth-sign-ins]";

pub async fn run(args: &[String]) -> anyhow::Result<()> {
    if args.first().map(String::as_str) != Some("copy") {
        bail!("{USAGE}");
    }
    let from = argument(args, "--from").context(USAGE)?;
    let to = argument(args, "--to").context(USAGE)?;
    let keep = args.iter().any(|arg| arg == "--keep-oauth-sign-ins");
    copy(PathBuf::from(from), Path::new(to), keep).await
}

/// A copy of a home, without the sign-ins that refreshing a copy would break.
async fn copy(from: PathBuf, to: &Path, keep_sign_ins: bool) -> anyhow::Result<()> {
    let destination = to.to_path_buf();
    tokio::task::spawn_blocking(move || copy_home(&from, &destination)).await??;
    if keep_sign_ins {
        println!("Copied to {}, with its OAuth sign-ins.", to.display());
        return Ok(());
    }
    match nerve_pi::home_copy::remove_oauth_sign_ins(to).await {
        Ok(removed) => {
            println!("Copied to {}.", to.display());
            for (what, names) in [
                ("Signed out of", removed.providers),
                ("Accounts that need sign-in", removed.accounts),
                ("Accounts with an unreadable credential", removed.unreadable),
            ] {
                if !names.is_empty() {
                    println!("{what}: {}", names.join(", "));
                }
            }
            Ok(())
        }
        // A copy that may still hold a sign-in must not be used.
        Err(error) => {
            std::fs::remove_dir_all(to).context("cannot delete the unsafe copy; delete it")?;
            Err(error).context("the sign-ins could not be removed; the copy was deleted")
        }
    }
}
