//! `nerve-server migrate --home <dir> [--dry-run]`: the offline upgrade. It takes the home
//! lock without waiting and starts no server.

use std::path::Path;

use anyhow::Context;
use nerve_config::home::HomeSettings;
use nerve_storage::home::is_fresh_home;
use nerve_storage::migrator::Migrator;
use nerve_storage::paths::{self, HomePaths};
use nerve_storage::secrets::SecretStore;
use nerve_storage::token::ensure_local_token;
use nerve_storage::tools::migrate_offline;
use tokio_util::sync::CancellationToken;

use crate::assets::Assets;
use crate::config::argument;
use crate::diagnostics::layer::LogSink;
use crate::diagnostics::logging;

const USAGE: &str = "Usage: nerve-server migrate --home <dir> [--dry-run]";

pub async fn run(args: &[String]) -> anyhow::Result<()> {
    let home = argument(args, "--home").context(USAGE)?;
    logging::init(LogSink::default());
    let home = paths::normalize(&std::path::absolute(home)?);
    let dry_run = args.iter().any(|arg| arg == "--dry-run");
    let migrator = Migrator {
        node: std::env::var_os("NERVE_NODE")
            .unwrap_or_else(|| "node".into())
            .into(),
        script: Assets::locate(std::env::var_os("NERVE_ASSETS_DIR")).migrator(),
    };
    upgrade(&home, &migrator, dry_run).await
}

async fn upgrade(home: &Path, migrator: &Migrator, dry_run: bool) -> anyhow::Result<()> {
    // A fresh home gets its token first: once it has a manifest, none is made.
    if !dry_run && is_fresh_home(home)? {
        ensure_local_token(home).await?;
    }
    let cancel = CancellationToken::new();
    let offline = migrate_offline(home, migrator, dry_run, |_| {}, &cancel).await?;
    let prepared = &offline.prepared;
    if prepared.fresh {
        if !dry_run {
            // Still under the lock.
            HomeSettings::new(HomePaths::new(home)).load(true).await?;
            SecretStore::new(home)
                .initialize_or_validate(prepared.unfinished)
                .await?;
        }
        let done = if dry_run {
            "would initialize"
        } else {
            "initialized"
        };
        println!("Fresh home: {done} at latest version (no steps run).");
    } else if prepared.ran_steps.is_empty() {
        println!("Migration plan: up to date");
    } else {
        println!("Migration plan: {}", prepared.ran_steps.join(", "));
    }
    Ok(())
}
