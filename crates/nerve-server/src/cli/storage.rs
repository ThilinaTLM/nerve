//! The hidden `nerve-server storage` subcommands, which `xtask` calls.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nerve_storage::StorageError;
use nerve_storage::tools::{Corruption, RehearseOptions, copy_home, rehearse};

use crate::config::argument;

use super::{history, secrets};

const USAGE: &str = "Usage: nerve-server storage <command>
  copy --from <home> --to <home> [--keep-oauth-sign-ins]
  rehearse --from <home> --slot N [--corrupt PRESET] [--data <dir>] [--keep] [--force-reset]
  validate-history --home <stopped home>
  copy-secrets --from <home> --to <home> [--access-tokens]
  oauth-status --home <home>";

pub async fn run(args: &[String]) -> anyhow::Result<()> {
    match args.first().map(String::as_str) {
        Some("copy") => {}
        Some("rehearse") => return run_rehearsal(&args[1..]).await,
        Some("validate-history") => return history::run(&args[1..]).await,
        Some("copy-secrets") => return secrets::copy(&args[1..]).await,
        Some("oauth-status") => return secrets::status(&args[1..]).await,
        _ => bail!("{USAGE}"),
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
    // Approvals name files by their path, so those of files in the home do not follow.
    let approvals = "Files in the home that you approved, such as config/agent.json and agent \
                     profiles, need approval again in the copy.";
    if keep_sign_ins {
        println!("Copied to {}, with its OAuth sign-ins.", to.display());
        println!("{approvals}");
        return Ok(());
    }
    match nerve_pi::home_copy::remove_oauth_sign_ins(to).await {
        Ok(removed) => {
            println!("Copied to {}.", to.display());
            println!("{approvals}");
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

/// Prepares a damaged or old copy in a development slot. No server is started.
async fn run_rehearsal(args: &[String]) -> anyhow::Result<()> {
    let from = argument(args, "--from").context("Expected --from HOME --slot N")?;
    let slot = argument(args, "--slot").context("Expected --from HOME --slot N")?;
    let slot: u32 = slot.parse().context("Expected a slot from 2 to 100.")?;
    let corrupt = argument(args, "--corrupt")
        .map(|name| {
            Corruption::from_name(name).with_context(|| format!("Unknown corruption preset {name}"))
        })
        .transpose()?;
    let options = RehearseOptions {
        source: from.into(),
        data: argument(args, "--data").unwrap_or("data").into(),
        slot,
        corrupt,
        force_reset: args.iter().any(|arg| arg == "--force-reset"),
    };
    let keep = args.iter().any(|arg| arg == "--keep");
    let runtime = tokio::runtime::Handle::current();
    let prepared = tokio::task::spawn_blocking(move || {
        rehearse(&options, |home| {
            runtime
                .block_on(nerve_pi::home_copy::remove_oauth_sign_ins(home))
                .map(drop)
                .map_err(|error| StorageError::Refused(error.to_string()))
        })
    })
    .await??;
    let home = prepared.home.display();
    let checksums = prepared.checksums.display();
    if let Some(damaged) = &prepared.corrupted {
        println!("Corrupted {}", damaged.display());
    }
    println!(
        "Next: cargo xtask server --slot {slot}\nUse the recovery UI to restore, stop the daemon, \
         then verify:\nsha256sum -c '{checksums}'\nOr migrate offline: nerve-server migrate \
         --home '{home}'"
    );
    eprintln!(
        "Copied credentials can access real providers. Projects contain only .nerve, not \
         working trees."
    );
    if !keep {
        println!(
            "After rehearsal, remove disposable files: rm -rf '{home}' '{}' '{checksums}'",
            prepared.projects.display()
        );
    }
    Ok(())
}
