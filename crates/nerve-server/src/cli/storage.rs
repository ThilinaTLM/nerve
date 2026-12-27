//! The hidden `nerve-server storage` subcommands, which `xtask` calls.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use nerve_storage::StorageError;
use nerve_storage::tools::{Corruption, RehearseOptions, copy_home, rehearse};

use super::{history, secrets};

const USAGE: &str = "Usage: nerve-server storage <command>
  copy --from <home> --to <home> [--keep-oauth-sign-ins]
  rehearse --from <home> --slot N [--corrupt PRESET] [--slots <dir>] [--keep] [--force-reset]
  validate-history --home <stopped home>
  copy-secrets --from <home> --to <home> [--access-tokens | --api-key <provider>]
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
    let options = Options::parse(&args[1..], &["--from", "--to"], &["--keep-oauth-sign-ins"])?;
    let from = options.value("--from").context(USAGE)?;
    let to = options.value("--to").context(USAGE)?;
    let keep = options.flag("--keep-oauth-sign-ins");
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

/// The options of one command. An unknown or repeated one is refused, so that a typo
/// never leads to a copy the user did not ask for.
struct Options<'a>(HashMap<&'a str, &'a str>);

impl<'a> Options<'a> {
    fn parse(args: &'a [String], valued: &[&str], flags: &[&str]) -> anyhow::Result<Self> {
        let mut found = HashMap::new();
        let mut args = args.iter().map(String::as_str).filter(|arg| *arg != "--");
        while let Some(key) = args.next() {
            let is_flag = flags.contains(&key);
            if !(is_flag || valued.contains(&key)) || found.contains_key(key) {
                bail!("Unknown or duplicate option {key}");
            }
            let value = if is_flag {
                ""
            } else {
                args.next()
                    .filter(|value| !value.is_empty() && !value.starts_with("--"))
                    .with_context(|| format!("Missing value for {key}"))?
            };
            found.insert(key, value);
        }
        Ok(Options(found))
    }

    fn value(&self, key: &str) -> Option<&'a str> {
        self.0.get(key).copied()
    }

    fn flag(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
}

fn rehearse_options(args: &[String]) -> anyhow::Result<(RehearseOptions, bool)> {
    let options = Options::parse(
        args,
        &["--from", "--slot", "--corrupt", "--slots"],
        &["--keep", "--force-reset"],
    )?;
    let (Some(from), Some(slot)) = (options.value("--from"), options.value("--slot")) else {
        bail!("Expected --from HOME --slot N");
    };
    let slot: u32 = slot.parse().context("Expected a slot from 2 to 100.")?;
    if slot == 1 {
        bail!("Rehearsal refuses slot 1");
    }
    let corrupt = options
        .value("--corrupt")
        .map(|name| {
            Corruption::from_name(name).with_context(|| format!("Unknown corruption preset {name}"))
        })
        .transpose()?;
    let rehearsal = RehearseOptions {
        source: from.into(),
        slots: options.value("--slots").unwrap_or("local/slots").into(),
        slot,
        corrupt,
        force_reset: options.flag("--force-reset"),
    };
    Ok((rehearsal, options.flag("--keep")))
}

/// Prepares a damaged or old copy in a development slot. No server is started.
async fn run_rehearsal(args: &[String]) -> anyhow::Result<()> {
    let (options, keep) = rehearse_options(args)?;
    let slot = options.slot;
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

#[cfg(test)]
#[path = "tests/storage_options.rs"]
mod tests;
