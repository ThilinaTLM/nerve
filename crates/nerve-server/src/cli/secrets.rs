//! `nerve-server storage copy-secrets` and `oauth-status`: credentials of a test home. Only
//! names and expiry times are printed, never values.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Context;
use nerve_pi::home_copy::{Copied, copy_api_key, copy_credentials, oauth_sessions};

use crate::config::argument;

const COPY: &str = "Usage: nerve-server storage copy-secrets --from <home> --to <home> \
                    [--access-tokens | --api-key <provider>]";
const STATUS: &str = "Usage: nerve-server storage oauth-status --home <home>";

pub async fn copy(args: &[String]) -> anyhow::Result<()> {
    let from = argument(args, "--from").context(COPY)?;
    let to = argument(args, "--to").context(COPY)?;
    if let Some(provider) = argument(args, "--api-key") {
        copy_api_key(Path::new(from), Path::new(to), provider).await?;
        println!("API key: {provider}");
        return Ok(());
    }
    let access_tokens = args.iter().any(|arg| arg == "--access-tokens");
    let copied = copy_credentials(Path::new(from), Path::new(to), access_tokens).await?;
    print(&copied, access_tokens);
    Ok(())
}

fn print(copied: &Copied, access_tokens: bool) {
    println!("API keys: {}", copied.api_keys.join(", "));
    println!(
        "Accounts: {} copied ({} need sign-in because provider tokens are not copied; \
         {} project-level skipped: project missing in the target).",
        copied.accounts, copied.need_sign_in, copied.skipped_projects
    );
    if copied.provider_config {
        println!("Copied config/providers.json.");
    }
    if !access_tokens {
        println!("OAuth sign-ins were not copied; pass --access-tokens to copy access tokens.");
        return;
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64);
    for session in &copied.oauth {
        let minutes = (session.expires - now).div_euclid(60_000);
        println!(
            "OAuth {}: expires in {minutes} minutes (no refresh token copied)",
            session.provider
        );
        if minutes < 15 {
            println!(
                "  WARNING: the source may refresh {} soon. Make a request there first, or \
                 rerun later.",
                session.provider
            );
        }
    }
    if copied.oauth.is_empty() {
        println!("No OAuth sessions in the source.");
    }
}

/// JSON: `{ "oauth": [{ "provider", "expires" }] }`, `expires` in epoch milliseconds.
pub async fn status(args: &[String]) -> anyhow::Result<()> {
    let home = argument(args, "--home").context(STATUS)?;
    let sessions = oauth_sessions(Path::new(home)).await?;
    let report = serde_json::json!({ "oauth": sessions });
    println!("{}", nerve_compat::json::stringify_value(&report));
    Ok(())
}
